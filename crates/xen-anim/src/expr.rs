//! A safe evaluator of the Python expressions drivers use: arithmetic, comparisons, conditionals, `math` functions, and
//! Blender's `clamp`, `lerp`, `smoothstep`. No attribute access, no calls into Python.
use xen_core::{Result, XenError};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op { Add, Sub, Mul, Div, FloorDiv, Mod, Pow, Lt, Le, Gt, Ge, Eq, Ne }
#[derive(Clone, Debug)]
enum Ex { Num(f64), Var(String), Neg(Box<Ex>), Not(Box<Ex>), Bin(Op, Box<Ex>, Box<Ex>), And(Box<Ex>, Box<Ex>), Or(Box<Ex>, Box<Ex>), Cmp(Box<Ex>, Vec<(Op, Ex)>), If(Box<Ex>, Box<Ex>, Box<Ex>), Call(String, Vec<Ex>), List(Vec<Ex>) }
/// A parsed expression.
#[derive(Clone, Debug)]
pub struct Expr { root: Ex, text: String }

#[derive(Clone, Debug, PartialEq)]
enum Tok { Num(f64), Name(String), Sym(&'static str), End }
const SYMS: [&str; 24] = ["**", "//", "<=", ">=", "==", "!=", "+", "-", "*", "/", "%", "<", ">", "(", ")", "[", "]", ",", ".", "&", "|", "^", "~", "="];

fn lex(s: &str) -> Result<Vec<Tok>> {
    let b = s.as_bytes(); let mut i = 0; let mut o = vec![];
    'next: while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() { i += 1; continue; }
        if c.is_ascii_digit() || (c == b'.' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let st = i;
            if c == b'0' && matches!(b.get(i + 1), Some(b'x' | b'X')) {
                i += 2; while i < b.len() && b[i].is_ascii_hexdigit() { i += 1; }
                o.push(Tok::Num(u64::from_str_radix(&s[st + 2..i], 16).map_err(|_| XenError::invalid(format!("bad number '{}' in expression '{s}'", &s[st..i])))? as f64)); continue;
            }
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.' || b[i] == b'_') { i += 1; }
            if i < b.len() && matches!(b[i], b'e' | b'E') { let k = if matches!(b.get(i + 1), Some(b'+' | b'-')) { i + 2 } else { i + 1 }; if b.get(k).is_some_and(|d| d.is_ascii_digit()) { i = k; while i < b.len() && b[i].is_ascii_digit() { i += 1; } } }
            o.push(Tok::Num(s[st..i].replace('_', "").parse().map_err(|_| XenError::invalid(format!("bad number '{}' in expression '{s}'", &s[st..i])))?)); continue;
        }
        if c.is_ascii_alphabetic() || c == b'_' || c >= 128 { let st = i; while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] >= 128) { i += 1; } o.push(Tok::Name(s[st..i].into())); continue; }
        for y in SYMS { if b[i..].starts_with(y.as_bytes()) { o.push(Tok::Sym(y)); i += y.len(); continue 'next; } }
        return Err(XenError::invalid(format!("unexpected '{}' in expression '{s}'", c as char)));
    }
    o.push(Tok::End); Ok(o)
}

struct P<'a> { t: Vec<Tok>, i: usize, s: &'a str, depth: u32 }
impl P<'_> {
    fn peek(&self) -> &Tok { &self.t[self.i] }
    fn sym(&mut self, y: &str) -> bool { if matches!(self.peek(), Tok::Sym(x) if *x == y) { self.i += 1; true } else { false } }
    fn word(&mut self, y: &str) -> bool { if matches!(self.peek(), Tok::Name(x) if x == y) { self.i += 1; true } else { false } }
    fn bad<T>(&self, m: &str) -> Result<T> { Err(XenError::invalid(format!("{m} in expression '{}'", self.s))) }
    fn ternary(&mut self) -> Result<Ex> {
        self.depth += 1; if self.depth > 100 { return self.bad("too deeply nested"); }
        let a = self.or()?;
        let r = if self.word("if") { let c = self.or()?; if !self.word("else") { return self.bad("'if' without 'else'"); } let b = self.ternary()?; Ex::If(c.into(), a.into(), b.into()) } else { a };
        self.depth -= 1; Ok(r)
    }
    fn or(&mut self) -> Result<Ex> { let mut a = self.and()?; while self.word("or") { a = Ex::Or(a.into(), self.and()?.into()); } Ok(a) }
    fn and(&mut self) -> Result<Ex> { let mut a = self.not()?; while self.word("and") { a = Ex::And(a.into(), self.not()?.into()); } Ok(a) }
    fn not(&mut self) -> Result<Ex> { let mut n = 0; while self.word("not") { n += 1; } let mut a = self.cmp()?; for _ in 0..n.min(2 + n % 2) { a = Ex::Not(a.into()); } Ok(a) }
    fn cmp(&mut self) -> Result<Ex> {
        let a = self.sum()?; let mut v = vec![];
        loop {
            let op = match self.peek() { Tok::Sym("<") => Op::Lt, Tok::Sym("<=") => Op::Le, Tok::Sym(">") => Op::Gt, Tok::Sym(">=") => Op::Ge, Tok::Sym("==") => Op::Eq, Tok::Sym("!=") => Op::Ne, _ => break };
            self.i += 1; v.push((op, self.sum()?));
        }
        Ok(if v.is_empty() { a } else { Ex::Cmp(a.into(), v) })
    }
    fn sum(&mut self) -> Result<Ex> { let mut a = self.prod()?; loop { let op = if self.sym("+") { Op::Add } else if self.sym("-") { Op::Sub } else { return Ok(a) }; a = Ex::Bin(op, a.into(), self.prod()?.into()); } }
    fn prod(&mut self) -> Result<Ex> { let mut a = self.unary()?; loop { let op = if self.sym("*") { Op::Mul } else if self.sym("//") { Op::FloorDiv } else if self.sym("/") { Op::Div } else if self.sym("%") { Op::Mod } else { return Ok(a) }; a = Ex::Bin(op, a.into(), self.unary()?.into()); } }
    fn unary(&mut self) -> Result<Ex> {
        let mut neg = false; loop { if self.sym("-") { neg = !neg; } else if !self.sym("+") { break; } }
        let a = self.power()?; Ok(if neg { Ex::Neg(a.into()) } else { a })
    }
    fn power(&mut self) -> Result<Ex> { let a = self.atom()?; if self.sym("**") { self.depth += 1; if self.depth > 100 { return self.bad("too deeply nested"); } let b = self.unary()?; self.depth -= 1; return Ok(Ex::Bin(Op::Pow, a.into(), b.into())); } Ok(a) }
    fn list(&mut self, end: &str) -> Result<Vec<Ex>> { let mut v = vec![]; while !self.sym(end) { v.push(self.ternary()?); if !self.sym(",") { if self.sym(end) { break; } return self.bad(&format!("missing '{end}'")); } } Ok(v) }
    fn atom(&mut self) -> Result<Ex> {
        let t = self.peek().clone(); self.i += 1;
        match t {
            Tok::Num(x) => Ok(Ex::Num(x)),
            Tok::Sym("(") => { let a = self.ternary()?; if self.sym(")") { return Ok(a); } if self.sym(",") { let mut v = vec![a]; v.extend(self.list(")")?); return Ok(Ex::List(v)); } self.bad("missing ')'") }
            Tok::Sym("[") => Ok(Ex::List(self.list("]")?)),
            Tok::Name(mut n) => {
                if n == "math" && self.sym(".") { match self.peek().clone() { Tok::Name(m) => { n = m; self.i += 1; } _ => return self.bad("a name must follow 'math.'") } }
                if matches!(self.peek(), Tok::Sym(".")) { return Err(XenError::unsupported(format!("attribute access on '{n}' in driver expression '{}'; add a driver variable that reads the property instead", self.s))); }
                if self.sym("(") { return Ok(Ex::Call(n, self.list(")")?)); }
                Ok(match n.as_str() { "True" => Ex::Num(1.0), "False" => Ex::Num(0.0), _ => Ex::Var(n) })
            }
            Tok::End => { self.i -= 1; self.bad("unexpected end") }
            Tok::Sym(y) => self.bad(&format!("unexpected '{y}'")),
        }
    }
}

impl Expr {
    pub fn parse(s: &str) -> Result<Expr> {
        let mut p = P { t: lex(s)?, i: 0, s, depth: 0 }; let root = p.ternary()?;
        if *p.peek() != Tok::End { return p.bad("something is left over after the end"); }
        Ok(Expr { root, text: s.into() })
    }
    /// Whether everything in it is known here: names from `names`, constants and the functions below, but none that are in `own`.
    pub fn plain(&self, names: &dyn Fn(&str) -> bool, own: &dyn Fn(&str) -> bool) -> bool {
        fn all(e: &Ex, n: &dyn Fn(&str) -> bool, own: &dyn Fn(&str) -> bool) -> bool {
            let go = |l: &[&Ex]| l.iter().all(|x| all(x, n, own));
            match e { Ex::Num(_) => true, Ex::Var(v) => n(v) || !own(v) && matches!(v.as_str(), "pi" | "e" | "tau" | "inf" | "nan"), Ex::Neg(a) | Ex::Not(a) => go(&[a]), Ex::Bin(_, a, b) | Ex::And(a, b) | Ex::Or(a, b) => go(&[a, b]), Ex::If(a, b, c) => go(&[a, b, c]), Ex::Cmp(a, v) => go(&[a]) && v.iter().all(|x| all(&x.1, n, own)),
                Ex::List(l) => l.iter().all(|x| all(x, n, own)), Ex::Call(f, l) => !own(f) && !matches!(call(f, &[]), Err(m) if m.starts_with("unknown function")) && l.iter().all(|x| all(x, n, own)) }
        }
        all(&self.root, names, own)
    }
    /// `vars` gives the value of a name; pi, e, tau, inf and nan are built in unless it knows them.
    pub fn eval(&self, vars: &dyn Fn(&str) -> Option<f64>) -> Result<f64> { self.root.eval(vars).map_err(|m| XenError::invalid(format!("{m} in expression '{}'", self.text))) }
}
pub fn eval(s: &str, vars: &dyn Fn(&str) -> Option<f64>) -> Result<f64> { Expr::parse(s)?.eval(vars) }

fn flat(v: &[Ex], vars: &dyn Fn(&str) -> Option<f64>) -> Result<Vec<f64>, String> { let mut o = vec![]; for e in v { match e { Ex::List(l) => for x in l { o.push(x.eval(vars)?); }, e => o.push(e.eval(vars)?) } } Ok(o) }
impl Ex {
    fn eval(&self, vars: &dyn Fn(&str) -> Option<f64>) -> Result<f64, String> {
        let b = |x: bool| x as u8 as f64;
        Ok(match self {
            Ex::Num(x) => *x,
            Ex::Var(n) => vars(n).or(match n.as_str() { "pi" => Some(std::f64::consts::PI), "e" => Some(std::f64::consts::E), "tau" => Some(std::f64::consts::TAU), "inf" => Some(f64::INFINITY), "nan" => Some(f64::NAN), _ => None }).ok_or_else(|| format!("unknown name '{n}' (add a driver variable of that name)"))?,
            Ex::Neg(a) => -a.eval(vars)?,
            Ex::Not(a) => b(a.eval(vars)? == 0.0),
            // Python's `and` and `or` give one of their operands.
            Ex::And(l, r) => { let x = l.eval(vars)?; if x == 0.0 { x } else { r.eval(vars)? } }
            Ex::Or(l, r) => { let x = l.eval(vars)?; if x != 0.0 { x } else { r.eval(vars)? } }
            Ex::If(c, x, y) => if c.eval(vars)? != 0.0 { x.eval(vars)? } else { y.eval(vars)? },
            Ex::Cmp(a, v) => { let mut l = a.eval(vars)?; for (op, r) in v { let r = r.eval(vars)?; if bin(*op, l, r)? == 0.0 { return Ok(0.0); } l = r; } 1.0 }
            Ex::Bin(op, l, r) => bin(*op, l.eval(vars)?, r.eval(vars)?)?,
            Ex::List(_) => return Err("a list only works inside min(), max() or sum()".into()),
            Ex::Call(n, a) => { let v = if matches!(n.as_str(), "min" | "max" | "sum" | "fsum") { flat(a, vars)? } else { a.iter().map(|x| x.eval(vars)).collect::<Result<_, _>>()? }; call(n, &v)? }
        })
    }
}
fn bin(op: Op, l: f64, r: f64) -> Result<f64, String> {
    let b = |x: bool| x as u8 as f64; let zero = || if r == 0.0 { Err("division by zero".to_string()) } else { Ok(()) };
    Ok(match op {
        Op::Add => l + r, Op::Sub => l - r, Op::Mul => l * r,
        Op::Div => { zero()?; l / r } Op::FloorDiv => { zero()?; (l / r).floor() } Op::Mod => { zero()?; let m = l % r; if m != 0.0 && (m < 0.0) != (r < 0.0) { m + r } else { m } }
        Op::Pow => { if l == 0.0 && r < 0.0 { return Err("0 to a negative power".into()); } let p = l.powf(r); if p.is_nan() && !l.is_nan() && !r.is_nan() { return Err("a negative number to a fractional power".into()); } p }
        Op::Lt => b(l < r), Op::Le => b(l <= r), Op::Gt => b(l > r), Op::Ge => b(l >= r), Op::Eq => b(l == r), Op::Ne => b(l != r),
    })
}
fn call(n: &str, a: &[f64]) -> Result<f64, String> {
    let need = |k: std::ops::RangeInclusive<usize>| if k.contains(&a.len()) { Ok(()) } else { Err(format!("{n}() takes {} arguments, got {}", if k.start() == k.end() { k.start().to_string() } else { format!("{} to {}", k.start(), k.end()) }, a.len())) };
    let one = |f: fn(f64) -> f64| -> Result<f64, String> { need(1..=1)?; let r = f(a[0]); if r.is_nan() && !a[0].is_nan() { Err(format!("{n}({}) is not defined", a[0])) } else { Ok(r) } };
    match n {
        "sin" => one(f64::sin), "cos" => one(f64::cos), "tan" => one(f64::tan), "asin" => one(f64::asin), "acos" => one(f64::acos), "atan" => one(f64::atan),
        "sinh" => one(f64::sinh), "cosh" => one(f64::cosh), "tanh" => one(f64::tanh), "asinh" => one(f64::asinh), "acosh" => one(f64::acosh), "atanh" => one(f64::atanh),
        "exp" => one(f64::exp), "expm1" => one(f64::exp_m1), "log1p" => one(f64::ln_1p), "sqrt" => one(f64::sqrt), "cbrt" => one(f64::cbrt),
        "log2" | "log10" => { need(1..=1)?; if a[0] <= 0.0 { return Err(format!("{n}({}) is not defined", a[0])); } Ok(if n == "log2" { a[0].log2() } else { a[0].log10() }) }
        "log" => { need(1..=2)?; if a.iter().any(|x| *x <= 0.0) || a.get(1) == Some(&1.0) { return Err("log() is not defined there".into()); } Ok(match a.get(1) { Some(b) => a[0].ln() / b.ln(), None => a[0].ln() }) }
        "abs" | "fabs" => one(f64::abs), "floor" => one(f64::floor), "ceil" => one(f64::ceil), "trunc" | "int" => one(f64::trunc), "float" => one(|x| x), "bool" => one(|x| (x != 0.0) as u8 as f64),
        "degrees" => one(f64::to_degrees), "radians" => one(f64::to_radians),
        "round" => { need(1..=2)?; let k = 10f64.powi(a.get(1).copied().unwrap_or(0.0) as i32); Ok((a[0] * k).round_ties_even() / k) }
        "atan2" => { need(2..=2)?; Ok(a[0].atan2(a[1])) } "pow" => { need(2..=2)?; bin(Op::Pow, a[0], a[1]) } "hypot" => Ok(a.iter().map(|x| x * x).sum::<f64>().sqrt()), "copysign" => { need(2..=2)?; Ok(a[0].copysign(a[1])) }
        "fmod" => { need(2..=2)?; if a[1] == 0.0 { Err("division by zero".into()) } else { Ok(a[0] % a[1]) } }
        "min" | "max" => { let (Some(&f), r) = (a.first(), a) else { return Err(format!("{n}() needs a value")) }; Ok(r.iter().fold(f, |x, &y| if (n == "min" && y < x) || (n == "max" && y > x) { y } else { x })) }
        "sum" | "fsum" => Ok(a.iter().sum()),
        "clamp" => { need(1..=3)?; let (lo, hi) = (a.get(1).copied().unwrap_or(0.0), a.get(2).copied().unwrap_or(1.0)); Ok(a[0].min(hi).max(lo)) }
        "lerp" => { need(3..=3)?; Ok(a[0] * (1.0 - a[2]) + a[1] * a[2]) }
        "smoothstep" => { need(3..=3)?; let t = if a[2] <= a[0] { 0.0 } else if a[2] >= a[1] { 1.0 } else { (a[2] - a[0]) / (a[1] - a[0]) }; Ok(t * t * (3.0 - 2.0 * t)) }
        "isnan" => { need(1..=1)?; Ok(a[0].is_nan() as u8 as f64) }
        _ => Err(format!("unknown function '{n}()'")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn python_rules() {
        let v = |n: &str| match n { "a" => Some(2.0), "b" => Some(-3.0), "frame" => Some(12.0), _ => None };
        for (s, want) in [("a+b*2", -4.0), ("-a**2", -4.0), ("2**-1", 0.5), ("2**3**2", 512.0), ("-7//2", -4.0), ("-7%3", 2.0), ("7%-3", -2.0), ("1 if a>1 else 5", 1.0), ("1<a<2", 0.0), ("1<a<=2", 1.0), ("not a", 0.0), ("0 or b", -3.0), ("a and b", -3.0),
            ("clamp((1-a)*.5+1)", 0.5), ("max(a, b, 7)", 7.0), ("min([a,b])", -3.0), ("math.sin(pi/2)", 1.0), ("round(2.5)", 2.0), ("frame/24", 0.5), ("(a == 2) * 3 + (a == 1)", 3.0), ("1e-3*1000", 1.0), ("degrees(pi)", 180.0), ("4*a*(1-a)", -8.0), ("smoothstep(0,2,1)", 0.5), ("0x10", 16.0), ("--a", 2.0), ("not not a", 1.0)] {
            let r = eval(s, &v).unwrap(); assert!((r - want).abs() < 1e-12, "{s} = {r}, not {want}");
        }
        for s in ["1/0", "a+", "foo", "foo(1)", "a b", "bpy.data", "sqrt(-1)", "(-1)**.5", "1 if a", "[1,2]", "sin()", "((((", "$"] { assert!(eval(s, &v).is_err(), "{s}"); }
        assert!(eval(&"(".repeat(5000), &v).is_err());
    }
}
