//! English Porter Stemmer ported from `zilib/src/english.rs` (zero external dependencies).

/* Ported from the python implementation in the links below. Code may look suspiciously like
 * another rust implementation (https://github.com/minhnhdo/rust-stem/blob/master/src/lib.rs) due
 * to convergence. I did reference the code there cross check whether my implementation was sane.
 * Original comments are kept for reference:
    """Porter Stemming Algorithm
    This is the Porter stemming algorithm, ported to Python from the
    version coded up in ANSI C by the author. It may be be regarded
    as canonical, in that it follows the algorithm presented in

    Porter, 1980, An algorithm for suffix stripping, Program, Vol. 14,
    no. 3, pp 130-137,

    only differing from it at the points maked --DEPARTURE-- below.

    See also http://www.tartarus.org/~martin/PorterStemmer

    The algorithm as described in the paper could be exactly replicated
    by adjusting the points of DEPARTURE, but this is barely necessary,
    because (a) the points of DEPARTURE are definitely improvements, and
    (b) no encoding of the Porter stemmer I have seen is anything like
    as exact as this version, even with the points of DEPARTURE!

    Vivake Gupta (v@nano.com)

    Release 1: January 2001

    Further adjustments by Santiago Bruno (bananabruno@gmail.com)
    to allow word input not restricted to one word per line, leading
    to:

    release 2: July 2008
    """
*/

/// Implementation of the Porter Stemming Algorithm in Rust.
pub struct PorterStemmer {
    b: Vec<u8>,
    k: usize,
    j: usize,
}

impl PorterStemmer {
    fn new(word: &str) -> Self {
        Self {
            b: word
                .chars()
                .filter(|c| c.is_ascii_alphabetic())
                .map(|c| c.to_ascii_lowercase() as u8)
                .collect::<Vec<u8>>(),
            k: 0,
            j: 0,
        }
    }

    fn cons(&self, i: usize) -> bool {
        match self.b[i] {
            b'a' | b'e' | b'i' | b'o' | b'u' => false,
            b'y' => {
                if i == 0 {
                    true
                } else {
                    !self.cons(i - 1)
                }
            }
            _ => true,
        }
    }

    fn m(&self) -> usize {
        let mut n: usize = 0;
        let mut i = 0;

        loop {
            if i >= self.j {
                return n;
            }
            if !self.cons(i) {
                break;
            }
            i += 1;
        }
        i += 1;
        loop {
            loop {
                if i >= self.j {
                    return n;
                }
                if self.cons(i) {
                    break;
                }
                i += 1;
            }
            i += 1;
            n += 1;
            loop {
                if i >= self.j {
                    return n;
                }
                if !self.cons(i) {
                    break;
                }
                i += 1;
            }
            i += 1;
        }
    }

    fn vowelinstem(&self) -> bool {
        for i in 0..self.j {
            if !self.cons(i) {
                return true;
            }
        }
        false
    }

    fn doublec(&self, j: usize) -> bool {
        if j < 1 {
            false
        } else if self.b[j] != self.b[j - 1] {
            false
        } else {
            self.cons(j)
        }
    }

    fn cvc(&self, i: usize) -> bool {
        if i < 2 || !self.cons(i) || self.cons(i - 1) || !self.cons(i - 2) {
            false
        } else {
            !matches!(self.b[i], b'w' | b'x' | b'y')
        }
    }

    fn ends(&mut self, s: &str) -> bool {
        let s_bytes = s.as_bytes();
        let length = s_bytes.len();
        if length > self.k {
            return false;
        }
        if &self.b[self.k - length..self.k] == s_bytes {
            self.j = self.k - length;
            true
        } else {
            false
        }
    }

    fn setto(&mut self, s: &str) {
        let s_bytes = s.as_bytes();
        let length = s_bytes.len();
        for (i, &byte) in s_bytes.iter().enumerate() {
            self.b[self.j + i] = byte;
        }
        self.k = self.j + length;
    }

    fn r(&mut self, s: &str) {
        if self.m() > 0 {
            self.setto(s);
        }
    }

    fn step1ab(&mut self) {
        if self.b[self.k - 1] == b's' {
            if self.ends("sses") {
                self.k -= 2;
            } else if self.ends("ies") {
                self.setto("i");
            } else if self.b[self.k - 2] != b's' {
                self.k -= 1;
            }
        }
        if self.ends("eed") {
            if self.m() > 0 {
                self.k -= 1;
            }
        } else if (self.ends("ed") || self.ends("ing")) && self.vowelinstem() {
            self.k = self.j;
            if self.ends("at") {
                self.setto("ate");
            } else if self.ends("bl") {
                self.setto("ble");
            } else if self.ends("iz") {
                self.setto("ize");
            } else if self.doublec(self.k - 1) {
                self.k -= 1;
                let ch = self.b[self.k - 1];
                if ch == b'l' || ch == b's' || ch == b'z' {
                    self.k += 1;
                }
            } else if self.m() == 1 && self.cvc(self.k - 1) {
                self.setto("e");
            }
        }
    }

    fn step1c(&mut self) {
        if self.ends("y") && self.vowelinstem() {
            self.b[self.k - 1] = b'i';
        }
    }

    fn step2(&mut self) {
        if self.k < 2 {
            return;
        }
        match self.b[self.k - 2] {
            b'a' => {
                if self.ends("ational") {
                    self.r("ate");
                } else if self.ends("tional") {
                    self.r("tion");
                }
            }
            b'c' => {
                if self.ends("enci") {
                    self.r("ence");
                } else if self.ends("anci") {
                    self.r("ance");
                }
            }
            b'e' => {
                if self.ends("izer") {
                    self.r("ize");
                }
            }
            b'l' => {
                if self.ends("bli") {
                    self.r("ble");
                } else if self.ends("alli") {
                    self.r("al");
                } else if self.ends("entli") {
                    self.r("ent");
                } else if self.ends("eli") {
                    self.r("e");
                } else if self.ends("ousli") {
                    self.r("ous");
                }
            }
            b'o' => {
                if self.ends("ization") {
                    self.r("ize");
                } else if self.ends("ation") {
                    self.r("ate");
                } else if self.ends("ator") {
                    self.r("ate");
                }
            }
            b's' => {
                if self.ends("alism") {
                    self.r("al");
                } else if self.ends("iveness") {
                    self.r("ive");
                } else if self.ends("fulness") {
                    self.r("ful");
                } else if self.ends("ousness") {
                    self.r("ous");
                }
            }
            b't' => {
                if self.ends("aliti") {
                    self.r("al");
                } else if self.ends("iviti") {
                    self.r("ive");
                } else if self.ends("biliti") {
                    self.r("ble");
                }
            }
            b'g' => {
                if self.ends("logi") {
                    self.r("log");
                }
            }
            _ => (),
        }
    }

    fn step3(&mut self) {
        if self.k == 0 {
            return;
        }
        match self.b[self.k - 1] {
            b'e' => {
                if self.ends("icate") {
                    self.r("ic");
                } else if self.ends("ative") {
                    self.r("");
                } else if self.ends("alize") {
                    self.r("al");
                }
            }
            b'i' => {
                if self.ends("iciti") {
                    self.r("ic");
                }
            }
            b'l' => {
                if self.ends("ical") {
                    self.r("ic");
                } else if self.ends("ful") {
                    self.r("");
                }
            }
            b's' => {
                if self.ends("ness") {
                    self.r("");
                }
            }
            _ => (),
        }
    }

    fn step4(&mut self) {
        if self.k < 2 {
            return;
        }
        match self.b[self.k - 2] {
            b'a' => {
                if !self.ends("al") {
                    return;
                }
            }
            b'c' => {
                if !self.ends("ance") && !self.ends("ence") {
                    return;
                }
            }
            b'e' => {
                if !self.ends("er") {
                    return;
                }
            }
            b'i' => {
                if !self.ends("ic") {
                    return;
                }
            }
            b'l' => {
                if !self.ends("able") && !self.ends("ible") {
                    return;
                }
            }
            b'n' => {
                if !self.ends("ant")
                    && !self.ends("ement")
                    && !self.ends("ment")
                    && !self.ends("ent")
                {
                    return;
                }
            }
            b'o' => {
                if !(self.ends("ion")
                    && self.j > 1
                    && (self.b[self.j - 1] == b's' || self.b[self.j - 1] == b't'))
                    && !self.ends("ou")
                {
                    return;
                }
            }
            b's' => {
                if !self.ends("ism") {
                    return;
                }
            }
            b't' => {
                if !self.ends("ate") && !self.ends("iti") {
                    return;
                }
            }
            b'u' => {
                if !self.ends("ous") {
                    return;
                }
            }
            b'v' => {
                if !self.ends("ive") {
                    return;
                }
            }
            b'z' => {
                if !self.ends("ize") {
                    return;
                }
            }
            _ => return,
        }
        if self.m() > 1 {
            self.k = self.j;
        }
    }

    fn step5(&mut self) {
        if self.k == 0 {
            return;
        }
        self.j = self.k;
        if self.b[self.k - 1] == b'e' {
            let a = self.m();
            if a > 1 || (a == 1 && !self.cvc(self.k - 2)) {
                self.k -= 1;
            }
        }
        if self.k > 0
            && self.b[self.k - 1] == b'l'
            && self.doublec(self.k - 1)
            && self.m() > 1
        {
            self.k -= 1;
        }
    }

    fn stem(&mut self) -> String {
        self.k = self.b.len();
        if self.k > 2 {
            self.step1ab();
            self.step1c();
            self.step2();
            self.step3();
            self.step4();
            self.step5();
        }
        String::from_utf8(self.b[..self.k].to_vec()).unwrap_or_default()
    }
}

/// Stems an ASCII English word using the `zilib` Porter Stemmer.
pub fn porter_stem(w: &str) -> String {
    let mut stemmer = PorterStemmer::new(w);
    stemmer.stem()
}
