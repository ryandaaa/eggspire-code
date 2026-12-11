use alacritty_terminal::event::VoidListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::vte::ansi::Processor;

struct TermSize {
    cols: usize,
    rows: usize,
}

impl Dimensions for TermSize {
    fn total_lines(&self) -> usize {
        self.rows
    }

    fn screen_lines(&self) -> usize {
        self.rows
    }

    fn columns(&self) -> usize {
        self.cols
    }
}

/// Embedded VT100/ANSI terminal state powered by `alacritty_terminal` for Milestone 2.
pub struct TerminalBuffer {
    term: Term<VoidListener>,
    parser: Processor,
    cols: usize,
    rows: usize,
}

impl TerminalBuffer {
    pub fn new(cols: usize, rows: usize) -> Self {
        let size = TermSize {
            cols: cols.max(20),
            rows: rows.max(5),
        };
        let term = Term::new(Config::default(), &size, VoidListener);
        Self {
            term,
            parser: Processor::new(),
            cols: size.cols,
            rows: size.rows,
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        self.cols = cols.max(20);
        self.rows = rows.max(5);
        self.term.resize(TermSize {
            cols: self.cols,
            rows: self.rows,
        });
    }

    pub fn clear(&mut self) {
        self.feed(b"\x1b[2J\x1b[H");
    }

    pub fn lines(&self) -> Vec<String> {
        let grid = self.term.grid();
        let mut out = Vec::with_capacity(self.rows);
        for row in 0..self.rows {
            let mut line = String::with_capacity(self.cols);
            for col in 0..self.cols {
                let cell = &grid[Line(row as i32)][Column(col)];
                line.push(cell.c);
            }
            out.push(line.trim_end().to_string());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_ansi_output_into_lines() {
        let mut buf = TerminalBuffer::new(80, 24);
        buf.feed(b"\x1b[32mhello\x1b[0m eggspire\r\nline 2");
        let lines = buf.lines();
        assert_eq!(lines[0], "hello eggspire");
        assert_eq!(lines[1], "line 2");
    }
}
