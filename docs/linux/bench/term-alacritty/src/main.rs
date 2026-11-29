use alacritty_terminal::{event::VoidListener, grid::Dimensions, term::{Config, Term}, vte::ansi::Processor};
use std::time::Instant;
struct Size; impl Dimensions for Size { fn total_lines(&self) -> usize { 40 } fn screen_lines(&self) -> usize { 40 } fn columns(&self) -> usize { 120 } }
fn main() {
    let bytes = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    for run in 1..=3 {
        let mut cfg = Config::default(); cfg.scrolling_history = 10000;
        let mut term = Term::new(cfg, &Size, VoidListener);
        let mut p: Processor = Processor::new();
        let t = Instant::now();
        for chunk in bytes.chunks(4096) { p.advance(&mut term, chunk); }
        let s = t.elapsed().as_secs_f64();
        println!("alacritty_terminal run {}: {:.3} s  {:.1} MB/s", run, s, bytes.len() as f64 / 1e6 / s);
    }
}
