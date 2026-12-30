// SPDX-License-Identifier: MIT
//! png2ansi: turn a picture into a colour terminal logo for fastfetch, neofetch and screenfetch.
//!
//!   cargo run --release -p png2ansi -- my.png overlay/airootfs/usr/share/mino/logo.ansi \
//!       --screenfetch overlay/airootfs/usr/share/mino/logo.screenfetch
//!
//! One terminal cell shows two vertically stacked pixels (half blocks, 24-bit colour), so a 40x40
//! pixel picture becomes 40 columns x 20 rows.
//!
//! Unlike the old Lua version, the picture is decoded directly by the `image` crate: there is no
//! ImageMagick subprocess, so this tool needs nothing beyond its own compiled binary.
//!
//! Options:
//!   --width N        logo width in columns (default 40)
//!   --frame N        pixels of a border to cut off all four sides first (default 0)
//!   --bg auto|R,G,B|none
//!                    background to make transparent by flood fill from the corners (default auto
//!                    = the most common corner colour after --frame; 'none' keeps the picture as is)
//!   --colors N       reduce to the N most common distinct colours (default 7; 0 = no reduction)
//!   --screenfetch P  also write a screenfetch art script to P
//!   --name TEXT      OS name shown by screenfetch (default "MinoLinux (Arch-based)")
//!
//! Downscaling takes the most common colour of each block (thin dark outlines are given extra
//! weight), which keeps flat illustrations crisp instead of blurring them.

use image::{GenericImageView, Rgba};
use std::collections::HashMap;
use std::collections::VecDeque;

fn die(msg: impl AsRef<str>) -> ! {
    eprintln!("png2ansi: {}", msg.as_ref());
    std::process::exit(1);
}

struct Opts {
    width: u32,
    frame: u32,
    bg: String,
    colors: usize,
    screenfetch: Option<String>,
    name: String,
}

const HELP: &str = "\
png2ansi: turn a picture into a colour terminal logo for fastfetch, neofetch and screenfetch.

  png2ansi SRC DST [options]

Options:
  --width N        logo width in columns (default 40)
  --frame N        pixels of a border to cut off all four sides first (default 0)
  --bg auto|R,G,B|none
                   background to make transparent by flood fill from the corners (default auto)
  --colors N       reduce to the N most common distinct colours (default 7; 0 = no reduction)
  --screenfetch P  also write a screenfetch art script to P
  --name TEXT      OS name shown by screenfetch (default \"MinoLinux (Arch-based)\")
";

fn parse_args() -> (Opts, String, String) {
    let mut opts = Opts {
        width: 40,
        frame: 0,
        bg: "auto".into(),
        colors: 7,
        screenfetch: None,
        name: "MinoLinux (Arch-based)".into(),
    };
    let mut positional = Vec::new();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        match a.as_str() {
            "-h" | "--help" => {
                print!("{HELP}");
                std::process::exit(0);
            }
            "--width" | "--frame" | "--colors" | "--bg" | "--screenfetch" | "--name" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    die(format!("option {a} needs a value"))
                };
                match a.as_str() {
                    "--width" => {
                        opts.width = val.parse().unwrap_or_else(|_| {
                            die(format!("--width needs an integer, got '{val}'"))
                        })
                    }
                    "--frame" => {
                        opts.frame = val.parse().unwrap_or_else(|_| {
                            die(format!("--frame needs an integer, got '{val}'"))
                        })
                    }
                    "--colors" => {
                        opts.colors = val.parse().unwrap_or_else(|_| {
                            die(format!("--colors needs an integer, got '{val}'"))
                        })
                    }
                    "--bg" => opts.bg = val.clone(),
                    "--screenfetch" => opts.screenfetch = Some(val.clone()),
                    "--name" => opts.name = val.clone(),
                    _ => unreachable!(),
                }
            }
            _ if a.starts_with("--") => die(format!("unknown option: {a}")),
            _ => positional.push(a.clone()),
        }
        i += 1;
    }
    if positional.len() != 2 {
        die("usage: png2ansi SRC DST [options]   (see --help)");
    }
    if opts.width < 1 {
        die("--width must be at least 1");
    }
    (opts, positional[0].clone(), positional[1].clone())
}

/// Round half to even, like Lua's / Python's banker's rounding (used so this tool's size math
/// matches the earlier Lua version pixel for pixel).
fn round_half_even(x: f64) -> i64 {
    let f = x.floor();
    let d = x - f;
    let fi = f as i64;
    if d < 0.5 {
        fi
    } else if d > 0.5 {
        fi + 1
    } else if fi % 2 == 0 {
        fi
    } else {
        fi + 1
    }
}

type Rgb = (u8, u8, u8);

fn main() {
    let (opts, src, dst) = parse_args();

    let img =
        image::open(&src).unwrap_or_else(|e| die(format!("cannot read the picture: {src} ({e})")));
    let (mut w, mut h) = img.dimensions();
    let mut buf: Vec<Rgba<u8>> = img.to_rgba8().pixels().copied().collect();
    let at = |buf: &[Rgba<u8>], w: u32, x: u32, y: u32| -> Rgba<u8> { buf[(y * w + x) as usize] };

    if opts.frame > 0 {
        if w <= 2 * opts.frame || h <= 2 * opts.frame {
            die("--frame is larger than the picture");
        }
        let (nw, nh) = (w - 2 * opts.frame, h - 2 * opts.frame);
        let mut out = Vec::with_capacity((nw * nh) as usize);
        for y in 0..nh {
            for x in 0..nw {
                out.push(at(&buf, w, x + opts.frame, y + opts.frame));
            }
        }
        buf = out;
        w = nw;
        h = nh;
    }

    // ---------- background removal ----------
    if opts.bg != "none" {
        let (br, bg_, bb) = if opts.bg == "auto" {
            let corners = [
                at(&buf, w, 0, 0),
                at(&buf, w, w - 1, 0),
                at(&buf, w, 0, h - 1),
                at(&buf, w, w - 1, h - 1),
            ];
            let mut best = corners[0];
            let mut best_n = 0;
            for &c in &corners {
                let n = corners.iter().filter(|&&d| d == c).count();
                if n > best_n {
                    best_n = n;
                    best = c;
                }
            }
            (best[0] as i32, best[1] as i32, best[2] as i32)
        } else {
            let parts: Vec<&str> = opts.bg.split(',').collect();
            if parts.len() != 3 {
                die("--bg must be auto, none or R,G,B");
            }
            let p: Result<Vec<i32>, _> = parts.iter().map(|s| s.parse()).collect();
            match p {
                Ok(v) => (v[0], v[1], v[2]),
                Err(_) => die("--bg must be auto, none or R,G,B"),
            }
        };
        let close = |p: Rgba<u8>| -> bool {
            (p[0] as i32 - br).abs() + (p[1] as i32 - bg_).abs() + (p[2] as i32 - bb).abs() <= 24
        };
        let mut mask = vec![false; (w * h) as usize];
        let mut queue: VecDeque<(u32, u32)> = VecDeque::new();
        for &(x, y) in &[(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
            let idx = (y * w + x) as usize;
            if !mask[idx] && close(at(&buf, w, x, y)) {
                mask[idx] = true;
                queue.push_back((x, y));
            }
        }
        while let Some((x, y)) = queue.pop_front() {
            let visit =
                |nx: i64, ny: i64, mask: &mut Vec<bool>, queue: &mut VecDeque<(u32, u32)>| {
                    if nx >= 0 && (nx as u32) < w && ny >= 0 && (ny as u32) < h {
                        let (nx, ny) = (nx as u32, ny as u32);
                        let idx = (ny * w + nx) as usize;
                        if !mask[idx] && close(at(&buf, w, nx, ny)) {
                            mask[idx] = true;
                            queue.push_back((nx, ny));
                        }
                    }
                };
            visit(x as i64 + 1, y as i64, &mut mask, &mut queue);
            visit(x as i64 - 1, y as i64, &mut mask, &mut queue);
            visit(x as i64, y as i64 + 1, &mut mask, &mut queue);
            visit(x as i64, y as i64 - 1, &mut mask, &mut queue);
        }
        for (i, m) in mask.iter().enumerate() {
            if *m {
                buf[i][3] = 0;
            }
        }
    }

    let opaque = |p: Rgba<u8>| p[3] > 127;
    let mut minx = None;
    let mut maxx = 0;
    let mut miny = None;
    let mut maxy = 0;
    for y in 0..h {
        for x in 0..w {
            if opaque(at(&buf, w, x, y)) {
                minx = Some(minx.map_or(x, |m: u32| m.min(x)));
                maxx = maxx.max(x);
                if miny.is_none() {
                    miny = Some(y);
                }
                maxy = y;
            }
        }
    }
    let (Some(minx), Some(miny)) = (minx, miny) else {
        die("nothing left after background removal")
    };
    let (cw, ch) = (maxx - minx + 1, maxy - miny + 1);
    let mut cropped = Vec::with_capacity((cw * ch) as usize);
    for y in miny..=maxy {
        for x in minx..=maxx {
            cropped.push(at(&buf, w, x, y));
        }
    }
    let (src_w, src_h) = (cw, ch);
    let buf = cropped;
    let at = move |x: u32, y: u32| -> Rgba<u8> { buf[(y * src_w + x) as usize] };

    // ---------- sizes, palette ----------
    let n_w = opts.width;
    let mut n_h = (round_half_even(src_h as f64 * n_w as f64 / src_w as f64)).max(2) as u32;
    n_h += n_h % 2;

    let pal: Option<Vec<Rgb>> = if opts.colors > 0 {
        let mut count: HashMap<Rgb, (u32, usize)> = HashMap::new(); // colour -> (count, first-seen order)
        let mut order = 0usize;
        for y in 0..src_h {
            for x in 0..src_w {
                let p = at(x, y);
                if opaque(p) {
                    let c = (p[0], p[1], p[2]);
                    let entry = count.entry(c).or_insert_with(|| {
                        order += 1;
                        (0, order)
                    });
                    entry.0 += 1;
                }
            }
        }
        let mut colors: Vec<(Rgb, u32, usize)> =
            count.into_iter().map(|(c, (n, o))| (c, n, o)).collect();
        colors.sort_by(|a, b| b.1.cmp(&a.1).then(a.2.cmp(&b.2)));
        let mut out: Vec<Rgb> = Vec::new();
        for (c, _, _) in colors {
            let far = out.iter().all(|&p| dist2(p, c) > 30.0 * 30.0);
            if far {
                out.push(c);
            }
            if out.len() == opts.colors {
                break;
            }
        }
        Some(out)
    } else {
        None
    };
    let darkest: Option<Rgb> = pal.as_ref().and_then(|p| {
        p.iter()
            .copied()
            .min_by_key(|c| c.0 as u32 + c.1 as u32 + c.2 as u32)
    });

    let snap = |c: Rgb| -> Rgb {
        match &pal {
            None => c,
            Some(p) => *p
                .iter()
                .min_by(|a, b| dist2(**a, c).partial_cmp(&dist2(**b, c)).unwrap())
                .unwrap(),
        }
    };

    // ---------- downscale: most common colour per block ----------
    let edges = |total: u32, n: u32| -> Vec<u32> {
        (0..=n)
            .map(|i| {
                if i == n {
                    total
                } else {
                    round_half_even(i as f64 * total as f64 / n as f64) as u32
                }
            })
            .collect()
    };
    let ex = edges(src_w, n_w);
    let ey = edges(src_h, n_h);

    let mut grid: Vec<Vec<Option<Rgb>>> = vec![vec![None; n_w as usize]; n_h as usize];
    for j in 0..n_h as usize {
        let ya = ey[j];
        let yb = ey[j + 1].max(ya + 1).min(src_h);
        for i in 0..n_w as usize {
            let xa = ex[i];
            let xb = ex[i + 1].max(xa + 1).min(src_w);
            let total = ((yb - ya) as u64) * ((xb - xa) as u64);
            if total == 0 {
                continue;
            }
            let mut opaque_n = 0u64;
            for y in ya..yb {
                for x in xa..xb {
                    if opaque(at(x, y)) {
                        opaque_n += 1;
                    }
                }
            }
            if (opaque_n as f64) / (total as f64) < 0.5 {
                continue;
            }
            // An ordered vote list, not a HashMap: ties must break the same way every time (the
            // first colour encountered keeps the lead), matching the earlier Python/Lua versions'
            // dict-preserves-insertion-order behaviour. A HashMap's iteration order is randomised
            // per run, which silently made a handful of boundary cells non-deterministic.
            let mut votes: Vec<(Rgb, f64)> = Vec::new();
            for y in ya..yb {
                for x in xa..xb {
                    let p = at(x, y);
                    if opaque(p) {
                        let c = snap((p[0], p[1], p[2]));
                        let weight = if Some(c) == darkest { 1.6 } else { 1.0 };
                        match votes.iter_mut().find(|(vc, _)| *vc == c) {
                            Some((_, v)) => *v += weight,
                            None => votes.push((c, weight)),
                        }
                    }
                }
            }
            let mut best: Option<(Rgb, f64)> = None;
            for (c, v) in votes {
                if best.map_or(true, |(_, bv)| v > bv) {
                    best = Some((c, v));
                }
            }
            grid[j][i] = best.map(|(c, _)| c);
        }
    }

    // ---------- ANSI rows ----------
    const UPPER: char = '\u{2580}';
    const LOWER: char = '\u{2584}';
    let rgb_params = |prefix: &str, c: Rgb| format!("{prefix};2;{};{};{}", c.0, c.1, c.2);

    let mut rows = Vec::with_capacity((n_h / 2) as usize);
    for y in (0..n_h as usize).step_by(2) {
        let mut st_fg: Option<Rgb> = None;
        let mut st_bg: Option<Rgb> = None;
        let mut line = String::new();
        for x in 0..n_w as usize {
            let t = grid[y][x];
            let b = grid[y + 1][x];
            let (ch, fg, bg) = match (t, b) {
                (Some(t), Some(b)) => (UPPER, Some(t), Some(b)),
                (Some(t), None) => (UPPER, Some(t), None),
                (None, Some(b)) => (LOWER, Some(b), None),
                (None, None) => (' ', st_fg, None),
            };
            let mut params = Vec::new();
            if fg != st_fg {
                if let Some(c) = fg {
                    params.push(rgb_params("38", c));
                }
            }
            if bg != st_bg {
                params.push(match bg {
                    Some(c) => rgb_params("48", c),
                    None => "49".to_string(),
                });
            }
            if !params.is_empty() {
                line.push_str("\x1b[");
                line.push_str(&params.join(";"));
                line.push('m');
            }
            line.push(ch);
            st_fg = fg;
            st_bg = bg;
        }
        line.push_str("\x1b[0m");
        rows.push(line);
    }
    let out_text = rows.join("\n") + "\n";
    std::fs::write(&dst, out_text).unwrap_or_else(|e| die(format!("cannot write {dst}: {e}")));

    if let Some(sf) = &opts.screenfetch {
        let gap = 2;
        let mut out = vec![
            "# MinoLinux logo for screenfetch:  screenfetch -a /usr/share/mino/logo.screenfetch"
                .to_string(),
            "# Generated by png2ansi; each line = one logo row + \"%s\" (the info column)."
                .to_string(),
            "startline=\"0\"".to_string(),
            format!("distro_more=\"{}\"", opts.name),
            format!("logowidth=\"{}\"", n_w + gap),
            "fulloutput=(".to_string(),
        ];
        let n = rows.len();
        for (i, r) in rows.iter().enumerate() {
            out.push(format!(
                "\"{r}{}%s\"{}",
                " ".repeat(gap as usize),
                if i == n - 1 { ")" } else { "" }
            ));
        }
        std::fs::write(sf, out.join("\n") + "\n")
            .unwrap_or_else(|e| die(format!("cannot write {sf}: {e}")));
    }

    println!(
        "done: {n_w} columns x {} rows, {} colours",
        rows.len(),
        pal.map(|p| p.len().to_string())
            .unwrap_or_else(|| "all".into())
    );
    println!("neofetch: set _mino_w={n_w} in ~/.config/neofetch/config.conf");
}

fn dist2(a: Rgb, b: Rgb) -> f64 {
    let d = |x: u8, y: u8| (x as f64 - y as f64).powi(2);
    d(a.0, b.0) + d(a.1, b.1) + d(a.2, b.2)
}
