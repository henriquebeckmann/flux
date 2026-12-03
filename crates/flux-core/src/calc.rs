//! The root search's calculator: a small recursive-descent evaluator. It only ever computes
//! numbers, so whatever the user types in the search field cannot reach anything else.
//!
//! ```text
//! expr    = term { ("+" | "-") term }
//! term    = unary { ("*" | "/" | "%" | "mod") unary }     (a missing operator multiplies: 2pi, 3(4+1))
//! unary   = ("-" | "+") unary | power
//! power   = postfix [ "^" unary ]                         (right associative: 2^3^2 = 2^(3^2))
//! postfix = primary { "!" }
//! primary = number | name | name "(" [ expr { "," expr } ] ")" | "(" expr ")"
//! ```

const MAX_LEN: usize = 500;
const MAX_DEPTH: usize = 50;

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Name(String),
    Op(char),
}

fn tokenize(src: &str) -> Result<Vec<(Tok, usize)>, String> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || c == '.' {
            let start = i;
            let mut text = String::new();
            let digits = |i: &mut usize, text: &mut String, allow_sep: bool| {
                while *i < chars.len() && (chars[*i].is_ascii_digit() || (allow_sep && chars[*i] == '_')) {
                    if chars[*i] != '_' {
                        text.push(chars[*i]);
                    }
                    *i += 1;
                }
            };
            digits(&mut i, &mut text, true);
            if i < chars.len() && chars[i] == '.' {
                text.push('.');
                i += 1;
                digits(&mut i, &mut text, false);
            }
            // an exponent only counts when digits follow it (`2e` stays `2 * e`)
            if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                let mut j = i + 1;
                if j < chars.len() && (chars[j] == '+' || chars[j] == '-') {
                    j += 1;
                }
                if j < chars.len() && chars[j].is_ascii_digit() {
                    text.push('e');
                    text.extend(&chars[i + 1..j]);
                    i = j;
                    digits(&mut i, &mut text, false);
                }
            }
            let value: f64 = text.parse().map_err(|_| format!("bad number '{}'", chars[start..i].iter().collect::<String>()))?;
            out.push((Tok::Num(value), start + 1));
        } else if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            out.push((Tok::Name(chars[start..i].iter().collect::<String>().to_lowercase()), start + 1));
        } else if c == '*' && chars.get(i + 1) == Some(&'*') {
            out.push((Tok::Op('^'), i + 1));
            i += 2;
        } else if "+-*/%^(),!".contains(c) {
            out.push((Tok::Op(c), i + 1));
            i += 1;
        } else {
            return Err(format!("unexpected '{c}' at position {}", i + 1));
        }
    }
    Ok(out)
}

struct Parser {
    toks: Vec<(Tok, usize)>,
    pos: usize,
    depth: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos).map(|(t, _)| t)
    }

    fn take(&mut self) -> Option<(Tok, usize)> {
        let t = self.toks.get(self.pos).cloned();
        self.pos += 1;
        t
    }

    fn is_op(&self, op: char) -> bool {
        self.peek() == Some(&Tok::Op(op))
    }

    fn is_name(&self, name: &str) -> bool {
        matches!(self.peek(), Some(Tok::Name(n)) if n == name)
    }

    fn expr(&mut self) -> Result<f64, String> {
        let mut v = self.term()?;
        while self.is_op('+') || self.is_op('-') {
            let plus = self.is_op('+');
            self.pos += 1;
            let r = self.term()?;
            v = if plus { v + r } else { v - r };
        }
        Ok(v)
    }

    fn term(&mut self) -> Result<f64, String> {
        let mut v = self.unary()?;
        loop {
            if self.is_op('*') {
                self.pos += 1;
                v *= self.unary()?;
            } else if self.is_op('/') {
                self.pos += 1;
                let d = self.unary()?;
                if d == 0.0 {
                    return Err("division by zero".into());
                }
                v /= d;
            } else if self.is_op('%') || self.is_name("mod") {
                self.pos += 1;
                let d = self.unary()?;
                if d == 0.0 {
                    return Err("division by zero".into());
                }
                v -= (v / d).floor() * d; // the sign follows the divisor, like Lua and Python
            } else if matches!(self.peek(), Some(Tok::Num(_) | Tok::Name(_))) || self.is_op('(') {
                v *= self.unary()?; // implicit multiplication
            } else {
                return Ok(v);
            }
        }
    }

    fn unary(&mut self) -> Result<f64, String> {
        if self.is_op('-') {
            self.pos += 1;
            return Ok(-self.unary()?);
        }
        if self.is_op('+') {
            self.pos += 1;
            return self.unary();
        }
        self.power()
    }

    fn power(&mut self) -> Result<f64, String> {
        let base = self.postfix()?;
        if self.is_op('^') {
            self.pos += 1;
            return Ok(base.powf(self.unary()?));
        }
        Ok(base)
    }

    fn postfix(&mut self) -> Result<f64, String> {
        let mut v = self.primary()?;
        while self.is_op('!') {
            self.pos += 1;
            v = factorial(v)?;
        }
        Ok(v)
    }

    fn primary(&mut self) -> Result<f64, String> {
        let Some((tok, pos)) = self.take() else { return Err("unexpected end of expression".into()) };
        match tok {
            Tok::Num(v) => Ok(v),
            Tok::Name(name) => {
                if self.is_op('(') {
                    self.pos += 1;
                    let mut args = vec![];
                    if !self.is_op(')') {
                        loop {
                            args.push(self.expr()?);
                            if self.is_op(',') {
                                self.pos += 1;
                            } else {
                                break;
                            }
                        }
                    }
                    if !self.is_op(')') {
                        return Err(format!("missing ')' after the arguments of {name}"));
                    }
                    self.pos += 1;
                    return call(&name, &args);
                }
                constant(&name).ok_or_else(|| format!("unknown name '{name}'"))
            }
            Tok::Op('(') => {
                self.depth += 1;
                if self.depth > MAX_DEPTH {
                    return Err("too many nested parentheses".into());
                }
                let v = self.expr()?;
                if !self.is_op(')') {
                    return Err("missing ')'".into());
                }
                self.pos += 1;
                self.depth -= 1;
                Ok(v)
            }
            Tok::Op(c) => Err(format!("unexpected '{c}' at position {pos}")),
        }
    }
}

fn constant(name: &str) -> Option<f64> {
    Some(match name {
        "pi" => std::f64::consts::PI,
        "e" => std::f64::consts::E,
        "tau" => std::f64::consts::TAU,
        "inf" => f64::INFINITY,
        _ => return None,
    })
}

fn factorial(n: f64) -> Result<f64, String> {
    if n < 0.0 || n.fract() != 0.0 {
        return Err("factorial needs a non-negative integer".into());
    }
    if n > 170.0 {
        return Ok(f64::INFINITY);
    }
    Ok((2..=n as u32).fold(1.0, |acc, i| acc * i as f64))
}

fn call(name: &str, args: &[f64]) -> Result<f64, String> {
    let one = || match args {
        [x] => Ok(*x),
        _ => Err(format!("{name} takes one argument")),
    };
    Ok(match name {
        "sqrt" => {
            let x = one()?;
            if x < 0.0 {
                return Err("sqrt of a negative number".into());
            }
            x.sqrt()
        }
        "abs" => one()?.abs(),
        "floor" => one()?.floor(),
        "ceil" => one()?.ceil(),
        "sin" => one()?.sin(),
        "cos" => one()?.cos(),
        "tan" => one()?.tan(),
        "asin" => one()?.asin(),
        "acos" => one()?.acos(),
        "atan" => one()?.atan(),
        "exp" => one()?.exp(),
        "ln" | "log" | "log2" => {
            let x = one()?;
            if x <= 0.0 {
                return Err(format!("{name} of a non-positive number"));
            }
            match name {
                "ln" => x.ln(),
                "log" => x.log10(),
                _ => x.log2(),
            }
        }
        "round" => match args {
            [x] => (x + 0.5).floor(),
            [x, digits] => {
                let m = 10f64.powf(*digits);
                (x * m + 0.5).floor() / m
            }
            _ => return Err("round takes one or two arguments".into()),
        },
        "min" | "max" => {
            let first = *args.first().ok_or_else(|| format!("{name} needs at least one argument"))?;
            args.iter().fold(first, |a, b| if name == "min" { a.min(*b) } else { a.max(*b) })
        }
        _ => return Err(format!("unknown function '{name}'")),
    })
}

/// Evaluates `src`, or says why it cannot.
pub fn eval(src: &str) -> Result<f64, String> {
    if src.chars().count() > MAX_LEN {
        return Err("expression too long".into());
    }
    let toks = tokenize(src)?;
    if toks.is_empty() {
        return Err("empty expression".into());
    }
    let mut p = Parser { toks, pos: 0, depth: 0 };
    let v = p.expr()?;
    if let Some((tok, pos)) = p.toks.get(p.pos) {
        let shown = match tok {
            Tok::Num(n) => format(*n),
            Tok::Name(n) => n.clone(),
            Tok::Op(c) => c.to_string(),
        };
        return Err(format!("unexpected '{shown}' at position {pos}"));
    }
    if v.is_nan() { Err("not a number".into()) } else { Ok(v) }
}

/// Compact display: integers without a decimal point, otherwise up to 12 significant digits.
pub fn format(n: f64) -> String {
    if n == f64::INFINITY {
        return "∞".into();
    }
    if n == f64::NEG_INFINITY {
        return "-∞".into();
    }
    if n.fract() == 0.0 && n.abs() < 1e15 {
        return format!("{}", n as i64);
    }
    // `%.12g`: 12 significant digits, fixed notation unless the exponent is very small or large.
    let sci = format!("{:.11e}", n);
    let (mantissa, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let trim = |s: &str| if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s.to_string() };
    if (-5..12).contains(&exp) {
        trim(&format!("{:.*}", (11 - exp).max(0) as usize, n))
    } else {
        format!("{}e{}{:02}", trim(mantissa), if exp < 0 { '-' } else { '+' }, exp.abs())
    }
}

/// `true` for something that is really a calculation: not a lone number or name (which would put
/// a result above every app for `42`, `pi` or `e`), and not just a signed number.
pub fn is_calculation(src: &str) -> bool {
    let Ok(toks) = tokenize(src) else { return false };
    match toks.as_slice() {
        [] | [_] => false,
        [(Tok::Op('+' | '-'), _), (Tok::Num(_), _)] => false,
        _ => true,
    }
}

/// The result of `src` when it is a calculation worth showing, formatted.
pub fn evaluate_for_display(src: &str) -> Option<String> {
    let src = src.trim();
    if !is_calculation(src) {
        return None;
    }
    eval(src).ok().map(format)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> f64 {
        eval(s).unwrap_or_else(|e| panic!("{s}: {e}"))
    }

    #[test]
    fn precedence_and_associativity() {
        assert_eq!(v("1 + 2 * 3"), 7.0);
        assert_eq!(v("(1 + 2) * 3"), 9.0);
        assert_eq!(v("2^3^2"), 512.0);
        assert_eq!(v("-2^2"), -4.0);
        assert_eq!(v("2 ** 10"), 1024.0);
        assert_eq!(v("2*(3+4)^2"), 98.0);
        assert_eq!(v("10 / 4"), 2.5);
    }

    #[test]
    fn modulo_follows_the_divisor_sign() {
        assert_eq!(v("7 % 3"), 1.0);
        assert_eq!(v("7 mod 3"), 1.0);
        assert_eq!(v("-7 % 3"), 2.0);
    }

    #[test]
    fn implicit_multiplication_constants_and_functions() {
        assert!((v("2pi") - std::f64::consts::TAU).abs() < 1e-12);
        assert_eq!(v("3(4+1)"), 15.0);
        assert_eq!(v("sqrt(16) + abs(-2)"), 6.0);
        assert_eq!(v("max(1, 5, 3) - min(4, 2)"), 3.0);
        assert_eq!(v("round(2.567, 1)"), 2.6);
        assert_eq!(v("5!"), 120.0);
        assert_eq!(v("2e"), 2.0 * std::f64::consts::E);
        assert_eq!(v("1_000 + 1e3"), 2000.0);
        assert_eq!(v("1.5e2"), 150.0);
    }

    #[test]
    fn errors_say_what_is_wrong() {
        assert_eq!(eval("1/0"), Err("division by zero".into()));
        assert_eq!(eval("5 % 0"), Err("division by zero".into()));
        assert_eq!(eval("(1+2"), Err("missing ')'".into()));
        assert_eq!(eval("2 +"), Err("unexpected end of expression".into()));
        assert_eq!(eval("foo(1)"), Err("unknown function 'foo'".into()));
        assert_eq!(eval("bar + 1"), Err("unknown name 'bar'".into()));
        assert_eq!(eval("sqrt(-1)"), Err("sqrt of a negative number".into()));
        assert_eq!(eval("ln(0)"), Err("ln of a non-positive number".into()));
        assert_eq!(eval("(-1)!"), Err("factorial needs a non-negative integer".into()));
        assert_eq!(eval("sqrt(1, 2)"), Err("sqrt takes one argument".into()));
        assert_eq!(eval("1 + $"), Err("unexpected '$' at position 5".into()));
        assert_eq!(eval("1 )"), Err("unexpected ')' at position 3".into()));
        assert!(eval("").is_err());
    }

    #[test]
    fn limits_length_and_nesting() {
        assert_eq!(eval(&"1+".repeat(300)), Err("expression too long".into()));
        let deep = format!("{}1{}", "(".repeat(51), ")".repeat(51));
        assert_eq!(eval(&deep), Err("too many nested parentheses".into()));
        assert_eq!(v(&format!("{}1{}", "(".repeat(50), ")".repeat(50))), 1.0);
        assert_eq!(v("171!"), f64::INFINITY);
    }

    #[test]
    fn formatting() {
        assert_eq!(format(4.0), "4");
        assert_eq!(format(-0.0), "0");
        assert_eq!(format(2.5), "2.5");
        assert_eq!(format(0.1 + 0.2), "0.3");
        assert_eq!(format(1.0 / 3.0), "0.333333333333");
        assert_eq!(format(f64::INFINITY), "∞");
        assert_eq!(format(f64::NEG_INFINITY), "-∞");
        assert_eq!(format(1e20), "1e+20");
        assert_eq!(format(1.5e-7), "1.5e-07");
        assert_eq!(format(123456789.125), "123456789.125");
        assert_eq!(format(std::f64::consts::PI), "3.14159265359");
    }

    #[test]
    fn only_real_calculations_are_shown() {
        for no in ["", "42", "pi", "e", "-5", "firefox", "2+", "visual studio", "1/0", "hello world"] {
            assert_eq!(evaluate_for_display(no), None, "{no}");
        }
        for (src, shown) in [("2+2", "4"), ("sqrt(9)", "3"), ("2pi", "6.28318530718"), ("5!", "120"), ("  2 * 3  ", "6"), ("pi e", "8.53973422267")] {
            assert_eq!(evaluate_for_display(src).as_deref(), Some(shown), "{src}");
        }
    }
}
