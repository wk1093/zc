// zc's Rust bridge generator: reads a crate's rustdoc JSON and writes
//   * a Rust bridge crate (`lib.rs`) of `extern "C"` thunks whose argument and
//     return types are laid out exactly like Z types, and
//   * one Z source file per public Rust module (`ns rust::<alias>::path;`).
// Usage: zc-rust-bridge <rustdoc.json> <alias> <crate lib name> <bridge dir> <z src dir> <target dir>
// The bridge is type-checked with `cargo check`; thunks that fail to compile are
// dropped (and listed in the Z sources as skipped) so the rest stays usable.
// No dependencies: it is built offline by zc.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::process::Command;

// ---------------------------------------------------------------- JSON

#[derive(Debug)]
enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(HashMap<String, J>),
}

static NULL: J = J::Null;

impl J {
    fn get(&self, k: &str) -> &J {
        match self {
            J::Obj(m) => m.get(k).unwrap_or(&NULL),
            _ => &NULL,
        }
    }
    fn s(&self) -> &str {
        match self {
            J::Str(s) => s,
            _ => "",
        }
    }
    fn arr(&self) -> &[J] {
        match self {
            J::Arr(a) => a,
            _ => &[],
        }
    }
    fn i(&self) -> Option<i64> {
        match self {
            J::Num(n) => Some(*n as i64),
            _ => None,
        }
    }
    fn b(&self) -> bool {
        matches!(self, J::Bool(true))
    }
    fn is_null(&self) -> bool {
        matches!(self, J::Null)
    }
    // The tag of an externally tagged enum value: `{"tag": ...}` or `"tag"`.
    fn tag(&self) -> (&str, &J) {
        match self {
            J::Obj(m) if m.len() == 1 => {
                let (k, v) = m.iter().next().unwrap();
                (k, v)
            }
            J::Str(s) => (s, &NULL),
            _ => ("", &NULL),
        }
    }
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn ws(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b'\n' | b'\r' | b'\t') {
            self.i += 1;
        }
    }
    fn value(&mut self) -> Result<J, String> {
        self.ws();
        let c = *self.s.get(self.i).ok_or("unexpected end of JSON")?;
        match c {
            b'{' => {
                self.i += 1;
                let mut m = HashMap::new();
                self.ws();
                if self.s.get(self.i) == Some(&b'}') {
                    self.i += 1;
                    return Ok(J::Obj(m));
                }
                loop {
                    self.ws();
                    let k = self.string()?;
                    self.ws();
                    if self.s.get(self.i) != Some(&b':') {
                        return Err("expected ':' in JSON".into());
                    }
                    self.i += 1;
                    let v = self.value()?;
                    m.insert(k, v);
                    self.ws();
                    match self.s.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            return Ok(J::Obj(m));
                        }
                        _ => return Err("expected ',' or '}' in JSON".into()),
                    }
                }
            }
            b'[' => {
                self.i += 1;
                let mut a = Vec::new();
                self.ws();
                if self.s.get(self.i) == Some(&b']') {
                    self.i += 1;
                    return Ok(J::Arr(a));
                }
                loop {
                    a.push(self.value()?);
                    self.ws();
                    match self.s.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            return Ok(J::Arr(a));
                        }
                        _ => return Err("expected ',' or ']' in JSON".into()),
                    }
                }
            }
            b'"' => Ok(J::Str(self.string()?)),
            b't' if self.s[self.i..].starts_with(b"true") => {
                self.i += 4;
                Ok(J::Bool(true))
            }
            b'f' if self.s[self.i..].starts_with(b"false") => {
                self.i += 5;
                Ok(J::Bool(false))
            }
            b'n' if self.s[self.i..].starts_with(b"null") => {
                self.i += 4;
                Ok(J::Null)
            }
            _ => {
                let start = self.i;
                while self.i < self.s.len() && matches!(self.s[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                    self.i += 1;
                }
                let t = std::str::from_utf8(&self.s[start..self.i]).unwrap_or("");
                t.parse::<f64>().map(J::Num).map_err(|_| format!("bad JSON number at byte {}", start))
            }
        }
    }
    fn string(&mut self) -> Result<String, String> {
        if self.s.get(self.i) != Some(&b'"') {
            return Err("expected string in JSON".into());
        }
        self.i += 1;
        let mut out = Vec::new();
        loop {
            let c = *self.s.get(self.i).ok_or("unterminated JSON string")?;
            self.i += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    let e = *self.s.get(self.i).ok_or("bad JSON escape")?;
                    self.i += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'u' => {
                            let mut cp = self.hex4()?;
                            if (0xd800..0xdc00).contains(&cp) && self.s[self.i..].starts_with(b"\\u") {
                                self.i += 2;
                                let lo = self.hex4()?;
                                cp = 0x10000 + ((cp - 0xd800) << 10) + (lo.wrapping_sub(0xdc00) & 0x3ff);
                            }
                            let ch = char::from_u32(cp).unwrap_or('\u{fffd}');
                            let mut buf = [0u8; 4];
                            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        }
                        other => out.push(other),
                    }
                }
                _ => out.push(c),
            }
        }
        String::from_utf8(out).map_err(|_| "invalid UTF-8 in JSON".into())
    }
    fn hex4(&mut self) -> Result<u32, String> {
        let h = self.s.get(self.i..self.i + 4).ok_or("bad \\u escape")?;
        self.i += 4;
        u32::from_str_radix(std::str::from_utf8(h).unwrap_or(""), 16).map_err(|_| "bad \\u escape".into())
    }
}

// ---------------------------------------------------------------- types

#[derive(Clone, Debug, PartialEq)]
enum Ty {
    Prim(String),
    Unit,
    Ref(bool, Box<Ty>),
    Slice(Box<Ty>),
    // `[T; N]`; `None` when N is not a literal (a const generic or expression).
    Array(Box<Ty>, Option<usize>),
    Tuple(Vec<Ty>),
    Path(Box<PathTy>),
    Dyn(Vec<PathTy>),
    Gen(String),
    Impl(Vec<PathTy>),
    // An `Fn*(inputs) -> output` bound chosen for a generic parameter.
    Closure(Vec<Ty>, Box<Ty>),
    Other(String),
}

const ID_STRIDE: i64 = 1i64 << 32;
fn gid(c: usize, id: i64) -> i64 { if id < 0 { -1 } else { (c as i64) * ID_STRIDE + id } }
fn cid_of(g: i64) -> usize { (g / ID_STRIDE) as usize }
fn raw_of(g: i64) -> i64 { g % ID_STRIDE }

#[derive(Clone, Debug, PartialEq)]
struct PathTy {
    id: i64,
    name: String,
    args: Vec<Ty>,
    binds: Vec<(String, Ty)>,
    paren: Option<(Vec<Ty>, Ty)>,
}

fn parse_path(j: &J, c: usize) -> PathTy {
    let full = j.get("path").s();
    let name = full.rsplit("::").next().unwrap_or("").to_string();
    let mut p = PathTy { id: gid(c, j.get("id").i().unwrap_or(-1)), name, args: vec![], binds: vec![], paren: None };
    let args = j.get("args");
    let (tag, a) = args.tag();
    if tag == "angle_bracketed" {
        for arg in a.get("args").arr() {
            let (k, v) = arg.tag();
            if k == "type" {
                p.args.push(parse_ty(v, c));
            }
        }
        for co in a.get("constraints").arr() {
            let (k, v) = co.get("binding").tag();
            if k == "equality" {
                let (vk, vv) = v.tag();
                if vk == "type" {
                    p.binds.push((co.get("name").s().to_string(), parse_ty(vv, c)));
                }
            }
        }
    } else if tag == "parenthesized" {
        let ins = a.get("inputs").arr().iter().map(|x| parse_ty(x, c)).collect();
        let out = if a.get("output").is_null() { Ty::Unit } else { parse_ty(a.get("output"), c) };
        p.paren = Some((ins, out));
    }
    p
}

fn parse_bounds(j: &J, c: usize) -> Vec<PathTy> {
    let mut out = vec![];
    for b in j.arr() {
        let (k, v) = b.tag();
        if k == "trait_bound" && v.get("modifier").s() != "maybe" {
            out.push(parse_path(v.get("trait"), c));
        }
    }
    out
}

fn parse_ty(j: &J, c: usize) -> Ty {
    let (k, v) = j.tag();
    match k {
        "primitive" => Ty::Prim(v.s().to_string()),
        "tuple" => {
            if v.arr().is_empty() {
                Ty::Unit
            } else {
                Ty::Tuple(v.arr().iter().map(|x| parse_ty(x, c)).collect())
            }
        }
        "borrowed_ref" => Ty::Ref(v.get("is_mutable").b(), Box::new(parse_ty(v.get("type"), c))),
        "slice" => Ty::Slice(Box::new(parse_ty(v, c))),
        "array" => Ty::Array(Box::new(parse_ty(v.get("type"), c)), v.get("len").s().trim().parse().ok()),
        "resolved_path" => Ty::Path(Box::new(parse_path(v, c))),
        "dyn_trait" => {
            let mut ts = vec![];
            for pt in v.get("traits").arr() {
                ts.push(parse_path(pt.get("trait"), c));
            }
            Ty::Dyn(ts)
        }
        "generic" => Ty::Gen(v.s().to_string()),
        "impl_trait" => Ty::Impl(parse_bounds(v, c)),
        _ => Ty::Other(k.to_string()),
    }
}

// Rust type syntax in a `[rust.ALIAS]` instantiation: `&str`, `&mut [u8]`,
// `(A, B)`, `Vec<T>`, `module::Type<'_>`, and `fn(A) -> R` for a Z callback.
struct TyText<'s> {
    s: &'s [u8],
    i: usize,
    scope: &'s [String],
}

impl<'s> TyText<'s> {
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn eat(&mut self, lit: &str) -> bool {
        self.ws();
        if self.s[self.i..].starts_with(lit.as_bytes()) {
            self.i += lit.len();
            return true;
        }
        false
    }
    fn word(&mut self) -> String {
        self.ws();
        let st = self.i;
        while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'_') {
            self.i += 1;
        }
        String::from_utf8_lossy(&self.s[st..self.i]).into_owned()
    }
    fn lifetime(&mut self) -> bool {
        if self.eat("'") {
            self.word();
            return true;
        }
        false
    }
    fn expect(&mut self, lit: &str) -> Result<(), String> {
        if self.eat(lit) { Ok(()) } else { Err(format!("expected `{}` in `{}`", lit, String::from_utf8_lossy(self.s))) }
    }
    // Comma-separated types up to `close`, skipping lifetimes.
    fn list(&mut self, g: &Gen, close: &str) -> Result<(Vec<Ty>, bool), String> {
        let mut out = vec![];
        let mut trailing = false;
        while !self.eat(close) {
            if self.i >= self.s.len() {
                return Err(format!("missing `{}` in `{}`", close, String::from_utf8_lossy(self.s)));
            }
            if !self.lifetime() {
                out.push(self.ty(g)?);
            }
            trailing = self.eat(",");
            if !trailing {
                self.expect(close)?;
                break;
            }
        }
        Ok((out, trailing))
    }
    fn ty(&mut self, g: &Gen) -> Result<Ty, String> {
        if self.eat("&") {
            self.lifetime();
            let save = self.i;
            let m = self.word() == "mut";
            if !m {
                self.i = save;
            }
            return Ok(Ty::Ref(m, Box::new(self.ty(g)?)));
        }
        if self.eat("[") {
            let t = self.ty(g)?;
            if self.eat(";") {
                let n = self.word();
                let n = n.parse::<usize>().map_err(|_| format!("expected an array length, found `{}`", n))?;
                self.expect("]")?;
                return Ok(Ty::Array(Box::new(t), Some(n)));
            }
            self.expect("]")?;
            return Ok(Ty::Slice(Box::new(t)));
        }
        if self.eat("(") {
            let (v, trailing) = self.list(g, ")")?;
            return Ok(match v.len() {
                0 => Ty::Unit,
                1 if !trailing => v.into_iter().next().unwrap(),
                _ => Ty::Tuple(v),
            });
        }
        let save = self.i;
        let mut w = self.word();
        if w == "impl" || w == "dyn" {
            w = self.word();
        }
        if matches!(w.as_str(), "fn" | "Fn" | "FnMut" | "FnOnce") {
            self.expect("(")?;
            let (ins, _) = self.list(g, ")")?;
            let out = if self.eat("->") { self.ty(g)? } else { Ty::Unit };
            return Ok(Ty::Closure(ins, Box::new(out)));
        }
        self.i = save;
        let mut segs = vec![];
        loop {
            let w = self.word();
            if w.is_empty() {
                return Err(format!("expected a type in `{}`", String::from_utf8_lossy(self.s)));
            }
            segs.push(w);
            if !self.eat("::") {
                break;
            }
        }
        let args = if self.eat("<") { self.list(g, ">")?.0 } else { vec![] };
        g.config_path(&segs, args, self.scope)
    }
}

// Splits on `sep` outside brackets.
fn split_top(s: &str, sep: char) -> Vec<String> {
    let mut out = vec![];
    let mut depth = 0i32;
    let mut cur = String::new();
    let mut prev = ' ';
    for c in s.chars() {
        match c {
            '<' | '(' | '[' => depth += 1,
            '>' if prev != '-' => depth -= 1,
            ')' | ']' => depth -= 1,
            _ => {}
        }
        if c == sep && depth == 0 {
            out.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
        prev = c;
    }
    if !cur.trim().is_empty() || !out.is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

fn subst(t: &Ty, m: &HashMap<String, Ty>) -> Ty {
    match t {
        Ty::Gen(g) => m.get(g).cloned().unwrap_or_else(|| t.clone()),
        Ty::Ref(mu, i) => Ty::Ref(*mu, Box::new(subst(i, m))),
        Ty::Slice(i) => Ty::Slice(Box::new(subst(i, m))),
        Ty::Array(i, n) => Ty::Array(Box::new(subst(i, m)), *n),
        Ty::Tuple(v) => Ty::Tuple(v.iter().map(|x| subst(x, m)).collect()),
        Ty::Closure(a, r) => Ty::Closure(a.iter().map(|x| subst(x, m)).collect(), Box::new(subst(r, m))),
        Ty::Path(p) => {
            let mut q = (**p).clone();
            q.args = q.args.iter().map(|x| subst(x, m)).collect();
            q.binds = q.binds.iter().map(|(n, x)| (n.clone(), subst(x, m))).collect();
            if let Some((a, r)) = &q.paren {
                q.paren = Some((a.iter().map(|x| subst(x, m)).collect(), subst(r, m)));
            }
            Ty::Path(Box::new(q))
        }
        Ty::Dyn(ts) => {
            let out = ts
                .iter()
                .map(|p| {
                    let mut q = p.clone();
                    q.args = q.args.iter().map(|x| subst(x, m)).collect();
                    q.binds = q.binds.iter().map(|(n, x)| (n.clone(), subst(x, m))).collect();
                    q
                })
                .collect();
            Ty::Dyn(out)
        }
        _ => t.clone(),
    }
}

fn show(t: &Ty) -> String {
    match t {
        Ty::Prim(p) => p.clone(),
        Ty::Unit => "()".into(),
        Ty::Ref(m, i) => format!("&{}{}", if *m { "mut " } else { "" }, show(i)),
        Ty::Slice(i) => format!("[{}]", show(i)),
        Ty::Array(i, Some(n)) => format!("[{}; {}]", show(i), n),
        Ty::Array(i, None) => format!("[{}; N]", show(i)),
        Ty::Tuple(v) => format!("({})", v.iter().map(show).collect::<Vec<_>>().join(", ")),
        Ty::Path(p) => {
            if p.args.is_empty() {
                p.name.clone()
            } else {
                format!("{}<{}>", p.name, p.args.iter().map(show).collect::<Vec<_>>().join(", "))
            }
        }
        Ty::Dyn(ts) => format!("dyn {}", ts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(" + ")),
        Ty::Gen(g) => g.clone(),
        Ty::Impl(_) => "impl Trait".into(),
        Ty::Closure(a, r) => format!("Fn({}) -> {}", a.iter().map(show).collect::<Vec<_>>().join(", "), show(r)),
        Ty::Other(k) if k == "qualified_path" => "an associated type".into(),
        Ty::Other(k) => k.replace('_', " "),
    }
}

fn has_gen(t: &Ty) -> bool {
    match t {
        Ty::Gen(_) | Ty::Impl(_) => true,
        Ty::Ref(_, i) | Ty::Slice(i) | Ty::Array(i, _) => has_gen(i),
        Ty::Tuple(v) => v.iter().any(has_gen),
        Ty::Closure(a, r) => a.iter().any(has_gen) || has_gen(r),
        Ty::Path(p) => p.args.iter().any(has_gen) || p.binds.iter().any(|(_, x)| has_gen(x)),
        Ty::Dyn(ts) => ts.iter().any(|p| p.args.iter().any(has_gen) || p.binds.iter().any(|(_, x)| has_gen(x))),
        _ => false,
    }
}

// Names that cannot be Z identifiers as they are.
const RESERVED: &[&str] = &[
    "auto", "break", "case", "char", "const", "continue", "default", "do", "double", "else", "enum", "extern", "float",
    "for", "goto", "if", "inline", "int", "long", "register", "restrict", "return", "short", "signed", "sizeof",
    "static", "struct", "switch", "typedef", "union", "unsigned", "void", "volatile", "while", "typeof", "alignof",
    "static_assert", "bool", "true", "false", "null", "str", "fn", "ok", "err", "some", "none", "defer", "generic",
    "interface", "implicit", "operator", "import", "ns", "cdep", "cextern", "export", "class", "in", "self", "result",
    "option", "auto", "size_t", "ssize_t", "ptrdiff_t", "wchar_t", "off_t", "int8_t", "int16_t", "int32_t",
    "int64_t", "uint8_t", "uint16_t", "uint32_t", "uint64_t", "intptr_t", "uintptr_t", "intmax_t", "uintmax_t",
    "main", "free", "c", "z", "r__", "asm", "new_", "errmsg", "error", "has", "val", "ptr", "owned",
];

fn zid(name: &str) -> String {
    let n = name.trim_start_matches("r#");
    if RESERVED.contains(&n) {
        format!("{}_", n)
    } else {
        n.to_string()
    }
}

fn snake(name: &str) -> String {
    let mut out = String::new();
    for (i, ch) in name.chars().enumerate() {
        if ch.is_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.extend(ch.to_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

// ---------------------------------------------------------------- model

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum DynWrap {
    Box,
    Arc,
}

#[derive(Clone, PartialEq)]
enum Kind {
    Handle,
    // Fieldless enum: a Z `enum`, converted by value.
    CEnum(Vec<String>),
    // `#[repr(C)]` plain struct with only public primitive fields: passed/sliced zero-copy.
    CStruct(Vec<(String, String, String, String)>), // (zfield, rfield, ztype, ffi_type)
    // `Box<dyn Trait>` / `Arc<dyn Trait>` trait object handle.
    DynHandle {
        wrap: DynWrap,
        trait_id: i64,
        trait_args: Vec<Ty>,
        trait_path: String,
    },
}

struct TypeInfo {
    id: i64,
    rname: String,
    rpath: String,
    lifetimes: usize,
    // Type parameters with defaults (`Parser<'a, F = Default>`): always
    // instantiated with the default, so they are left out of spellings.
    defaults: Vec<Ty>,
    // Concrete type arguments for an instantiated generic type (`FftPlanner<f32>`).
    type_args: Vec<Ty>,
    type_map: HashMap<String, Ty>,
    zname: String,
    kind: Kind,
    data_enum: bool,
    copy: bool,
    clone: bool,
    debug: bool,
    display: bool,
    eq: bool,
    default: bool,
    sync: bool,
    from_str_ref: bool,
    deref_str: bool,
    iter_item: Option<Ty>,
    inherent: Vec<i64>,
    trait_impls: Vec<(i64, i64)>,
}

struct CrateDoc<'a> {
    name: String,
    mount: Vec<String>, // path prefix under root crate (empty for root crate)
    index: &'a HashMap<String, J>,
    paths: &'a HashMap<String, J>,
    ext: HashMap<i64, String>,
    root: i64,
}

// One generated unit: Rust thunks plus the Z text that uses them. Units that
// fail `cargo check` are dropped and reported as skipped.
struct Unit {
    module: Vec<String>,
    desc: String,
    rust: String,
    z: String,
}

#[derive(Default)]
struct ZMod {
    typedefs: Vec<String>,
    skipped: Vec<String>,
}

struct Conv {
    z: String,
    ffi: String,
    code: String,
}

impl Conv {
    fn new(z: impl Into<String>, ffi: impl Into<String>, code: impl Into<String>) -> Conv {
        Conv { z: z.into(), ffi: ffi.into(), code: code.into() }
    }
    fn apply(&self, v: &str) -> String {
        self.code.replace('$', v)
    }
}

struct Gen<'a> {
    crates: Vec<CrateDoc<'a>>,
    ext_canon: HashMap<(String, Vec<String>), i64>,
    lib: String,
    alias: String,
    types: Vec<TypeInfo>,
    type_by_id: HashMap<i64, usize>,
    type_inst_map: HashMap<(i64, String), usize>,
    dyn_map: HashMap<(DynWrap, i64, String), usize>,
    dyn_queue: Vec<usize>,
    generic_types: Vec<(i64, Vec<String>, String, Vec<String>)>,
    traits: HashMap<i64, String>,
    mods: BTreeMap<Vec<String>, ZMod>,
    // Items found per module: (rust name, item id).
    fns: Vec<(Vec<String>, String, i64)>,
    consts: Vec<(Vec<String>, String, i64)>,
    units: Vec<Unit>,
    syms: HashSet<String>,
    // Impl generics bound to a type's parameter defaults, per impl id.
    impl_maps: HashMap<i64, HashMap<String, Ty>>,
    cur_map: HashMap<String, Ty>,
    // `[rust.ALIAS]` instantiations of generic items, and the keys used so far.
    inst: BTreeMap<String, Vec<String>>,
    inst_used: HashSet<String>,
}

// `[P; N]`, `[[P; N]; M]`, ...: the Z and FFI types of the primitive element `P`.
fn array_prim(t: &Ty) -> Option<(&'static str, &'static str)> {
    match t {
        Ty::Array(e, Some(_)) => match &**e {
            Ty::Prim(p) if p != "char" && p != "bool" => prim_z(p),
            Ty::Array(..) => array_prim(e),
            _ => None,
        },
        _ => None,
    }
}

fn prim_z(p: &str) -> Option<(&'static str, &'static str)> {
    Some(match p {
        "i8" => ("int8_t", "i8"),
        "i16" => ("int16_t", "i16"),
        "i32" => ("int32_t", "i32"),
        "i64" => ("int64_t", "i64"),
        "u8" => ("uint8_t", "u8"),
        "u16" => ("uint16_t", "u16"),
        "u32" => ("uint32_t", "u32"),
        "u64" => ("uint64_t", "u64"),
        "usize" => ("size_t", "usize"),
        "isize" => ("ssize_t", "isize"),
        "f32" => ("float", "f32"),
        "f64" => ("double", "f64"),
        "bool" => ("bool", "bool"),
        _ => return None,
    })
}

impl<'a> Gen<'a> {
    fn item(&self, g: i64) -> Option<&'a J> {
        if g < 0 {
            return None;
        }
        let c = self.crates.get(cid_of(g))?;
        let it = c.index.get(&raw_of(g).to_string())?;
        if it.get("crate_id").i() == Some(0) {
            Some(it)
        } else {
            None
        }
    }

    fn path_entry(&self, g: i64) -> Option<(&CrateDoc<'a>, &'a J)> {
        if g < 0 {
            return None;
        }
        let c = self.crates.get(cid_of(g))?;
        let p = c.paths.get(&raw_of(g).to_string())?;
        Some((c, p))
    }

    fn canon(&self, g: i64) -> i64 {
        if g < 0 {
            return -1;
        }
        if self.item(g).is_some() {
            return g;
        }
        if let Some((c, p)) = self.path_entry(g) {
            let krate = p.get("crate_id").i().unwrap_or(-1);
            let cname = if krate == 0 { Some(&c.name) } else { c.ext.get(&krate) };
            if let Some(cn) = cname {
                let segs: Vec<String> = p.get("path").arr().iter().map(|s| s.s().to_string()).collect();
                if let Some(&cg) = self.ext_canon.get(&(cn.clone(), segs)) {
                    return cg;
                }
            }
        }
        g
    }

    fn is_std_id(&self, g: i64) -> bool {
        let Some((c, p)) = self.path_entry(g) else { return false };
        let k = p.get("crate_id").i().unwrap_or(-1);
        c.ext.get(&k).map_or(false, |n| n == "core" || n == "std" || n == "alloc")
    }

    // `Some(name)` for items of std/core/alloc.
    fn std_name(&self, g: i64) -> Option<&'a str> {
        let (c, p) = self.path_entry(g)?;
        let krate = p.get("crate_id").i()?;
        let cname = c.ext.get(&krate)?;
        if cname == "std" || cname == "core" || cname == "alloc" {
            p.get("path").arr().last().map(|s| s.s())
        } else {
            None
        }
    }

    fn std_is(&self, t: &Ty, name: &str) -> bool {
        match t {
            Ty::Path(p) => self.std_name(p.id) == Some(name),
            _ => false,
        }
    }

    // Expands crate-local type aliases and canonicalizes cross-crate IDs.
    fn norm(&self, t: &Ty, depth: usize) -> Ty {
        if depth > 8 {
            return t.clone();
        }
        match t {
            Ty::Path(p) => {
                let cid = self.canon(p.id);
                if let Some(it) = self.item(cid) {
                    let (k, v) = it.get("inner").tag();
                    if k == "type_alias" {
                        let mut m = HashMap::new();
                        let mut i = 0;
                        for gp in v.get("generics").get("params").arr() {
                            if gp.get("kind").tag().0 == "type" {
                                if let Some(a) = p.args.get(i) {
                                    m.insert(gp.get("name").s().to_string(), a.clone());
                                }
                                i += 1;
                            }
                        }
                        let target = subst(&parse_ty(v.get("type"), cid_of(cid)), &m);
                        return self.norm(&target, depth + 1);
                    }
                }
                let mut q = (**p).clone();
                q.id = cid;
                q.args = q.args.iter().map(|x| self.norm(x, depth + 1)).collect();
                q.binds = q.binds.iter().map(|(n, x)| (n.clone(), self.norm(x, depth + 1))).collect();
                if let Some((a, r)) = &q.paren {
                    q.paren = Some((a.iter().map(|x| self.norm(x, depth + 1)).collect(), self.norm(r, depth + 1)));
                }
                Ty::Path(Box::new(q))
            }
            Ty::Dyn(ts) => {
                let out = ts
                    .iter()
                    .map(|p| {
                        let mut q = p.clone();
                        q.id = self.canon(p.id);
                        q.args = q.args.iter().map(|x| self.norm(x, depth + 1)).collect();
                        q.binds = q.binds.iter().map(|(n, x)| (n.clone(), self.norm(x, depth + 1))).collect();
                        q
                    })
                    .collect();
                Ty::Dyn(out)
            }
            Ty::Ref(m, i) => Ty::Ref(*m, Box::new(self.norm(i, depth + 1))),
            Ty::Slice(i) => Ty::Slice(Box::new(self.norm(i, depth + 1))),
            Ty::Array(i, n) => Ty::Array(Box::new(self.norm(i, depth + 1)), *n),
            Ty::Tuple(v) => Ty::Tuple(v.iter().map(|x| self.norm(x, depth + 1)).collect()),
            _ => t.clone(),
        }
    }

    fn args_key(&self, args: &[Ty]) -> String {
        args.iter().map(show).collect::<Vec<_>>().join(",")
    }

    fn local_type(&self, t: &Ty) -> Option<&TypeInfo> {
        match t {
            Ty::Path(p) => {
                let cid = self.canon(p.id);
                if !p.args.is_empty() {
                    if let Some(&ti) = self.type_inst_map.get(&(cid, self.args_key(&p.args))) {
                        return Some(&self.types[ti]);
                    }
                }
                self.type_by_id.get(&cid).map(|&i| &self.types[i])
            }
            _ => None,
        }
    }

    fn is_str_like(&self, t: &Ty) -> bool {
        self.std_is(t, "String")
            || (self.std_is(t, "Cow") && matches!(t, Ty::Path(p) if p.args.first() == Some(&Ty::Prim("str".into()))))
            || (self.std_is(t, "Box") && matches!(t, Ty::Path(p) if p.args.first() == Some(&Ty::Prim("str".into()))))
            || self.local_type(t).map_or(false, |ti| ti.deref_str)
    }

    // ------------------------------------------------ discovery

    fn discover(&mut self) {
        let mut queue: std::collections::VecDeque<(i64, Vec<String>)> = Default::default();
        let mut seen: HashSet<(i64, Vec<String>)> = HashSet::new();
        for cidx in 0..self.crates.len() {
            queue.push_back((self.crates[cidx].root, self.crates[cidx].mount.clone()));
        }
        let mut found_types: Vec<(i64, Vec<String>, String)> = vec![];
        while let Some((mid, path)) = queue.pop_front() {
            if !seen.insert((mid, path.clone())) || path.len() > 8 {
                continue;
            }
            let cidx = cid_of(mid);
            let Some(m) = self.item(mid) else { continue };
            for child in m.get("inner").get("module").get("items").arr() {
                let Some(raw_cid) = child.i() else { continue };
                let cid = gid(cidx, raw_cid);
                let Some(it) = self.item(cid) else { continue };
                if it.get("visibility").s() != "public" {
                    continue;
                }
                let (k, v) = it.get("inner").tag();
                match k {
                    "use" => {
                        let Some(raw_tid) = v.get("id").i() else { continue };
                        let tid = self.canon(gid(cidx, raw_tid));
                        let Some(target) = self.item(tid) else { continue };
                        let tk = target.get("inner").tag().0;
                        if v.get("is_glob").b() {
                            if tk == "module" {
                                queue.push_back((tid, path.clone()));
                            }
                        } else if tk == "module" {
                            // Skip re-exporting an external crate's own root twice if already mounted.
                            if cid_of(tid) != cidx && self.crates[cid_of(tid)].root == tid {
                                continue;
                            }
                            let mut p = path.clone();
                            p.push(v.get("name").s().to_string());
                            queue.push_back((tid, p));
                        } else {
                            self.named(tid, v.get("name").s(), &path, &mut found_types);
                        }
                    }
                    "module" => {
                        let mut p = path.clone();
                        p.push(it.get("name").s().to_string());
                        queue.push_back((cid, p));
                    }
                    _ => self.named(cid, it.get("name").s(), &path, &mut found_types),
                }
            }
        }
        // Instantiate generic types requested in `[rust.ALIAS]` now that all concrete types are known.
        self.instantiate_generic_types();
        // Z names: the Rust name when unique, else qualified by module path.
        self.assign_znames();
        for (id, path, name) in found_types {
            let Some(&ti) = self.type_by_id.get(&id) else { continue };
            let zname = self.types[ti].zname.clone();
            if path.is_empty() && zid(&name) == zname {
                continue;
            }
            if path.is_empty() && self.types.iter().any(|t| t.zname == zid(&name)) {
                continue;
            }
            let td = format!("typedef @{} {};", zname, zid(&name));
            let m = self.mods.entry(path).or_default();
            if !m.typedefs.contains(&td) {
                m.typedefs.push(td);
            }
        }
    }

    fn assign_znames(&mut self) {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for t in &self.types {
            let base = self.type_base_name(t);
            *counts.entry(base).or_default() += 1;
        }
        let mut used: HashSet<String> = HashSet::new();
        for i in 0..self.types.len() {
            if !self.types[i].zname.is_empty() {
                used.insert(self.types[i].zname.clone());
            }
        }
        for i in 0..self.types.len() {
            if !self.types[i].zname.is_empty() {
                continue;
            }
            let base = self.type_base_name(&self.types[i]);
            let cand = if counts[&base] > 1 && self.types[i].type_args.is_empty() {
                let segs: Vec<&str> = self.types[i].rpath.trim_start_matches("::").split("::").skip(1).collect();
                segs.join("_")
            } else {
                base
            };
            let mut z = zid(&cand);
            let mut k = 1;
            while !used.insert(z.clone()) {
                k += 1;
                z = format!("{}_{}", zid(&cand), k);
            }
            self.types[i].zname = z;
        }
    }

    fn type_base_name(&self, t: &TypeInfo) -> String {
        if t.type_args.is_empty() {
            t.rname.clone()
        } else {
            let suf = t.type_args.iter().map(|a| self.ty_slug(a)).collect::<Vec<_>>().join("_");
            format!("{}_{}", t.rname, suf)
        }
    }

    fn ty_slug(&self, t: &Ty) -> String {
        match t {
            Ty::Prim(p) => p.clone(),
            Ty::Path(p) => p.name.clone(),
            Ty::Ref(m, i) => format!("{}{}", if *m { "mut_" } else { "ref_" }, self.ty_slug(i)),
            Ty::Slice(i) => format!("slice_{}", self.ty_slug(i)),
            Ty::Array(i, Some(n)) => format!("array{}_{}", n, self.ty_slug(i)),
            _ => "t".into(),
        }
    }

    fn instantiate_generic_types(&mut self) {
        let gts = self.generic_types.clone();
        for (id, path, rname, gparams) in gts {
            let mut full_v = path.clone();
            full_v.push(rname.clone());
            let full = full_v.join("::");
            let key = if self.inst.contains_key(&full) {
                Some(full.clone())
            } else {
                None
            };
            let Some(key) = key else { continue };
            let list = self.inst[&key].clone();
            self.inst_used.insert(key);
            let Some(it) = self.item(id) else { continue };
            let (k, v) = it.get("inner").tag();
            let cidx = cid_of(id);
            let mut lifetimes = 0;
            for gp in v.get("generics").get("params").arr() {
                if gp.get("kind").tag().0 == "lifetime" {
                    lifetimes += 1;
                }
            }
            let impls = v.get("impls").arr().iter().filter_map(|x| x.i().map(|r| gid(cidx, r))).collect::<Vec<_>>();
            let mut rpath = format!("::{}", self.lib);
            for s in &path {
                rpath.push_str("::");
                rpath.push_str(s);
            }
            rpath.push_str("::");
            rpath.push_str(&rname);
            for inst in list {
                let parts = split_top(&inst, ',');
                if parts.len() != gparams.len() {
                    self.skip(&path, &rname, &format!("instantiation `{}` gives {} type(s) for {} generic parameter(s)", inst, parts.len(), gparams.len()));
                    continue;
                }
                let mut targs = vec![];
                let mut tmap = HashMap::new();
                let mut bad = None;
                for (gp, pt) in gparams.iter().zip(&parts) {
                    match self.config_ty(pt, &path) {
                        Ok(ty) => {
                            tmap.insert(gp.clone(), ty.clone());
                            targs.push(ty);
                        }
                        Err(e) => bad = Some(e),
                    }
                }
                if let Some(e) = bad {
                    self.skip(&path, &rname, &format!("instantiation `{}`: {}", inst, e));
                    continue;
                }
                let akey = self.args_key(&targs);
                if self.type_inst_map.contains_key(&(id, akey.clone())) {
                    continue;
                }
                let kind = if k == "struct" {
                    self.check_c_struct(it, cidx, &tmap).unwrap_or(Kind::Handle)
                } else {
                    Kind::Handle
                };
                let ti = self.types.len();
                self.type_inst_map.insert((id, akey), ti);
                self.types.push(TypeInfo {
                    id,
                    rname: rname.clone(),
                    rpath: rpath.clone(),
                    lifetimes,
                    defaults: vec![],
                    type_args: targs,
                    type_map: tmap,
                    zname: String::new(),
                    kind,
                    data_enum: k == "enum",
                    copy: false,
                    clone: false,
                    debug: false,
                    display: false,
                    eq: false,
                    default: false,
                    sync: false,
                    from_str_ref: false,
                    deref_str: false,
                    iter_item: None,
                    inherent: impls.clone(),
                    trait_impls: vec![],
                });
            }
        }
    }

    // Detects `#[repr(C)]` plain structs whose public fields are all primitives.
    fn check_c_struct(&self, it: &J, cidx: usize, tmap: &HashMap<String, Ty>) -> Option<Kind> {
        let mut is_repr_c = false;
        for a in it.get("attrs").arr() {
            let r = a.get("repr");
            if !r.is_null() && r.get("kind").s() == "c" && r.get("align").is_null() && r.get("packed").is_null() {
                is_repr_c = true;
            }
        }
        if !is_repr_c {
            return None;
        }
        let plain = it.get("inner").get("struct").get("kind").get("plain");
        if plain.is_null() {
            return None;
        }
        let fids = plain.get("fields").arr();
        if fids.is_empty() {
            return None;
        }
        let mut out = vec![];
        for fid in fids {
            let raw = fid.i()?;
            let f = self.item(gid(cidx, raw))?;
            if f.get("visibility").s() != "public" {
                return None;
            }
            let rname = f.get("name").s().to_string();
            let ty = self.norm(&subst(&parse_ty(f.get("inner").get("struct_field"), cidx), tmap), 0);
            let Ty::Prim(p) = ty else { return None };
            let (z, ffi) = prim_z(&p)?;
            out.push((zid(&rname), rname, z.to_string(), ffi.to_string()));
        }
        Some(Kind::CStruct(out))
    }

    fn named(&mut self, id: i64, name: &str, path: &[String], found: &mut Vec<(i64, Vec<String>, String)>) {
        let Some(it) = self.item(id) else { return };
        let cidx = cid_of(id);
        let (k, v) = it.get("inner").tag();
        self.mods.entry(path.to_vec()).or_default();
        match k {
            "struct" | "enum" => {
                let mut lifetimes = 0;
                let mut defaults = vec![];
                let mut req_params = vec![];
                for gp in v.get("generics").get("params").arr() {
                    let (gk, gv) = gp.get("kind").tag();
                    match gk {
                        "lifetime" => lifetimes += 1,
                        "type" if !gv.get("default").is_null() => defaults.push(parse_ty(gv.get("default"), cidx)),
                        "type" => req_params.push(gp.get("name").s().to_string()),
                        _ => return,
                    }
                }
                if !req_params.is_empty() {
                    if !self.generic_types.iter().any(|(gid0, p0, n0, _)| *gid0 == id && p0 == path && n0 == name) {
                        self.generic_types.push((id, path.to_vec(), name.to_string(), req_params));
                    }
                    return;
                }
                if !self.type_by_id.contains_key(&id) {
                    let mut rpath = format!("::{}", self.lib);
                    for s in path {
                        rpath.push_str("::");
                        rpath.push_str(s);
                    }
                    rpath.push_str("::");
                    rpath.push_str(name);
                    let mut kind = Kind::Handle;
                    let mut data_enum = false;
                    if k == "enum" {
                        let mut names = vec![];
                        let mut plain = !v.get("has_stripped_variants").b();
                        for vid in v.get("variants").arr() {
                            let Some(var) = vid.i().and_then(|i| self.item(gid(cidx, i))) else { plain = false; continue };
                            if var.get("inner").get("variant").get("kind").s() != "plain" {
                                plain = false;
                            }
                            names.push(var.get("name").s().to_string());
                        }
                        if plain && !names.is_empty() {
                            kind = Kind::CEnum(names);
                        } else {
                            data_enum = true;
                        }
                    } else if defaults.is_empty() {
                        if let Some(cs) = self.check_c_struct(it, cidx, &HashMap::new()) {
                            kind = cs;
                        }
                    }
                    let impls = v.get("impls").arr().iter().filter_map(|x| x.i().map(|r| gid(cidx, r))).collect::<Vec<_>>();
                    self.type_by_id.insert(id, self.types.len());
                    self.types.push(TypeInfo {
                        id,
                        rname: name.to_string(),
                        rpath,
                        lifetimes,
                        defaults,
                        type_args: vec![],
                        type_map: HashMap::new(),
                        zname: String::new(),
                        kind,
                        data_enum,
                        copy: false,
                        clone: false,
                        debug: false,
                        display: false,
                        eq: false,
                        default: false,
                        sync: false,
                        from_str_ref: false,
                        deref_str: false,
                        iter_item: None,
                        inherent: impls,
                        trait_impls: vec![],
                    });
                }
                found.push((id, path.to_vec(), name.to_string()));
            }
            "function" => {
                if !self.fns.iter().any(|(p, n, _)| p == path && n == name) {
                    self.fns.push((path.to_vec(), name.to_string(), id));
                }
            }
            "constant" | "static" => {
                if !self.consts.iter().any(|(p, n, _)| p == path && n == name) {
                    self.consts.push((path.to_vec(), name.to_string(), id));
                }
            }
            "trait" => {
                if !self.traits.contains_key(&id) {
                    let mut rpath = format!("::{}", self.lib);
                    for s in path {
                        rpath.push_str("::");
                        rpath.push_str(s);
                    }
                    rpath.push_str("::");
                    rpath.push_str(name);
                    self.traits.insert(id, rpath);
                }
            }
            _ => {}
        }
    }

    // An impl applies when its type generics only fill defaulted parameters
    // of the type (`impl<F: Bound> Parser<'_, F>`) or match an instantiated
    // generic type (`impl<T: FftNum> FftPlanner<T>` for `FftPlanner<f32>`).
    fn impl_map(&self, im: &J, cidx: usize, for_ty: &Ty, ti: usize) -> Option<HashMap<String, Ty>> {
        let Ty::Path(fp) = for_ty else { return None };
        let tinfo = &self.types[ti];
        let mut map = HashMap::new();
        if !tinfo.type_args.is_empty() {
            if fp.args.len() != tinfo.type_args.len() {
                return None;
            }
            for (j, a) in fp.args.iter().enumerate() {
                let conc = &tinfo.type_args[j];
                match a {
                    Ty::Gen(g) => {
                        if let Some(prev) = map.get(g) {
                            if prev != conc {
                                return None;
                            }
                        } else {
                            map.insert(g.clone(), conc.clone());
                        }
                    }
                    _ if &self.norm(a, 0) == conc => {}
                    _ => return None,
                }
            }
        } else {
            let defaults = &tinfo.defaults;
            for (j, a) in fp.args.iter().enumerate() {
                let d = defaults.get(j)?;
                match (a, d) {
                    (Ty::Gen(g), _) => {
                        map.insert(g.clone(), d.clone());
                    }
                    (Ty::Path(x), Ty::Path(y)) if self.canon(x.id) == self.canon(y.id) => {}
                    _ if a == d => {}
                    _ => return None,
                }
            }
        }
        for g in im.get("generics").get("params").arr() {
            let (k, v) = g.get("kind").tag();
            match k {
                "lifetime" => {}
                "type" if v.get("is_synthetic").b() => return None,
                "type" if map.contains_key(g.get("name").s()) => {}
                _ => return None,
            }
        }
        let _ = cidx;
        Some(map)
    }

    // Classifies each type's impls: std traits become flags, crate traits
    // contribute methods.
    fn scan_impls(&mut self) {
        for ti in 0..self.types.len() {
            if matches!(self.types[ti].kind, Kind::DynHandle { .. }) {
                continue;
            }
            let impls = std::mem::take(&mut self.types[ti].inherent);
            let tid = self.types[ti].id;
            let mut inherent = vec![];
            for iid in impls {
                let cidx = cid_of(iid);
                let Some(it) = self.item(iid) else { continue };
                let im = it.get("inner").get("impl");
                if im.is_null() {
                    continue;
                }
                let for_ty = parse_ty(im.get("for"), cidx);
                if !matches!(&for_ty, Ty::Path(p) if self.canon(p.id) == tid) {
                    continue;
                }
                let Some(map) = self.impl_map(im, cidx, &for_ty, ti) else { continue };
                if !map.is_empty() {
                    self.impl_maps.insert(iid, map.clone());
                }
                let tr = im.get("trait");
                if tr.is_null() {
                    inherent.push(iid);
                    continue;
                }
                if !im.get("blanket_impl").is_null() {
                    continue;
                }
                let tp = parse_path(tr, cidx);
                let tcid = self.canon(tp.id);
                let is_std = self.is_std_id(tp.id);
                if im.get("is_synthetic").b() {
                    if tp.name == "Sync" {
                        self.types[ti].sync = !im.get("is_negative").b();
                    }
                    continue;
                }
                if im.get("is_negative").b() {
                    continue;
                }
                if is_std {
                    let eq_self = tp.name == "PartialEq" && (tp.args.is_empty() || matches!(&tp.args[0], Ty::Path(p) if self.canon(p.id) == tid));
                    let t = &mut self.types[ti];
                    match tp.name.as_str() {
                        "Copy" => t.copy = true,
                        "Clone" => t.clone = true,
                        "Debug" => t.debug = true,
                        "Display" => t.display = true,
                        "Default" => t.default = true,
                        "PartialEq" => {
                            if eq_self {
                                t.eq = true
                            }
                        }
                        "From" => {
                            if matches!(tp.args.first(), Some(Ty::Ref(false, s)) if **s == Ty::Prim("str".into())) {
                                t.from_str_ref = true
                            }
                        }
                        "Deref" | "Iterator" => {
                            for x in im.get("items").arr() {
                                let Some(a) = x.i().and_then(|i| self.item(gid(cidx, i))) else { continue };
                                let at = a.get("inner").get("assoc_type");
                                if at.is_null() {
                                    continue;
                                }
                                let ty = subst(&parse_ty(at.get("type"), cidx), &map);
                                let tt = &mut self.types[ti];
                                if tp.name == "Deref" && a.get("name").s() == "Target" && ty == Ty::Prim("str".into()) {
                                    tt.deref_str = true;
                                }
                                if tp.name == "Iterator" && a.get("name").s() == "Item" {
                                    tt.iter_item = Some(ty);
                                }
                            }
                        }
                        _ => {}
                    }
                } else if self.traits.contains_key(&tcid) && tp.args.is_empty() {
                    self.types[ti].trait_impls.push((iid, tcid));
                }
            }
            self.types[ti].inherent = inherent;
        }
        for ti in 0..self.types.len() {
            if let Some(item) = self.types[ti].iter_item.clone() {
                let n = self.norm(&item, 0);
                self.types[ti].iter_item = Some(n);
            }
        }
    }

    // ------------------------------------------------ type mapping

    fn handle_rty(&self, t: &TypeInfo, lt: &str) -> String {
        if let Kind::DynHandle { wrap, trait_args, trait_path, .. } = &t.kind {
            let mut inner = trait_path.clone();
            if !trait_args.is_empty() {
                if let Some(args) = trait_args.iter().map(|a| self.rty(a)).collect::<Option<Vec<_>>>() {
                    inner = format!("{}<{}>", trait_path, args.join(", "));
                }
            }
            return match wrap {
                DynWrap::Box => format!("::std::boxed::Box<dyn {} + 'static>", inner),
                DynWrap::Arc => format!("::std::sync::Arc<dyn {} + 'static>", inner),
            };
        }
        let mut args: Vec<String> = vec![lt.to_string(); t.lifetimes];
        if !t.type_args.is_empty() {
            for a in &t.type_args {
                if let Some(s) = self.rty(a) {
                    args.push(s);
                }
            }
        }
        if args.is_empty() {
            t.rpath.clone()
        } else {
            format!("{}<{}>", t.rpath, args.join(", "))
        }
    }

    // A Rust spelling of `t` for closure parameter annotations and generic type args.
    fn rty(&self, t: &Ty) -> Option<String> {
        Some(match t {
            Ty::Prim(p) => p.clone(),
            Ty::Unit => "()".into(),
            Ty::Ref(m, i) => format!("&{}{}", if *m { "mut " } else { "" }, self.rty(i)?),
            Ty::Slice(i) => format!("[{}]", self.rty(i)?),
            Ty::Array(i, Some(n)) => format!("[{}; {}]", self.rty(i)?, n),
            Ty::Tuple(v) => format!("({},)", v.iter().map(|x| self.rty(x)).collect::<Option<Vec<_>>>()?.join(", ")),
            Ty::Dyn(ts) => {
                let tr = ts.iter().find(|p| !self.is_auto_trait(p))?;
                let tp = self.traits.get(&self.canon(tr.id))?;
                if tr.args.is_empty() {
                    format!("dyn {}", tp)
                } else {
                    let args = tr.args.iter().map(|x| self.rty(x)).collect::<Option<Vec<_>>>()?;
                    format!("dyn {}<{}>", tp, args.join(", "))
                }
            }
            Ty::Path(p) => {
                if let Some(ti) = self.local_type(t) {
                    return Some(self.handle_rty(ti, "'_"));
                }
                let n = self.std_name(p.id)?;
                let args = p.args.iter().map(|x| self.rty(x)).collect::<Option<Vec<_>>>()?;
                match n {
                    "String" => "::std::string::String".into(),
                    "Vec" => format!("::std::vec::Vec<{}>", args.join(", ")),
                    "Option" => format!("::std::option::Option<{}>", args.join(", ")),
                    "Box" => format!("::std::boxed::Box<{}>", args.join(", ")),
                    "Arc" => format!("::std::sync::Arc<{}>", args.join(", ")),
                    _ => return None,
                }
            }
            _ => return None,
        })
    }

    fn is_auto_trait(&self, p: &PathTy) -> bool {
        self.is_std_id(p.id) && matches!(p.name.as_str(), "Send" | "Sync" | "Unpin" | "UnwindSafe" | "RefUnwindSafe" | "Sized")
    }

    // Registers a `Box<dyn Trait>` / `Arc<dyn Trait>` handle type on demand and returns its index.
    fn ensure_dyn_type(&mut self, wrap: DynWrap, dyn_traits: &[PathTy]) -> Option<usize> {
        let tr = dyn_traits.iter().find(|p| !self.is_auto_trait(p))?;
        let trid = self.canon(tr.id);
        let trait_path = self.traits.get(&trid)?.clone();
        if tr.args.iter().any(has_gen) {
            return None;
        }
        let args: Vec<Ty> = tr.args.iter().map(|a| self.norm(a, 0)).collect();
        let akey = self.args_key(&args);
        if let Some(&ti) = self.dyn_map.get(&(wrap, trid, akey.clone())) {
            return Some(ti);
        }
        let tr_item = self.item(trid)?;
        let rname = tr_item.get("name").s().to_string();
        let base = if args.is_empty() {
            rname.clone()
        } else {
            format!("{}_{}", rname, args.iter().map(|a| self.ty_slug(a)).collect::<Vec<_>>().join("_"))
        };
        let mut z = zid(&base);
        if self.types.iter().any(|t| t.zname == z) {
            let pfx = match wrap { DynWrap::Box => "Box", DynWrap::Arc => "Arc" };
            z = zid(&format!("{}{}", pfx, base));
        }
        let mut k = 1;
        let orig = z.clone();
        while self.types.iter().any(|t| t.zname == z) {
            k += 1;
            z = format!("{}_{}", orig, k);
        }
        let ti = self.types.len();
        self.dyn_map.insert((wrap, trid, akey), ti);
        self.dyn_queue.push(ti);
        self.types.push(TypeInfo {
            id: trid,
            rname,
            rpath: trait_path.clone(),
            lifetimes: 0,
            defaults: vec![],
            type_args: args.clone(),
            type_map: HashMap::new(),
            zname: z,
            kind: Kind::DynHandle { wrap, trait_id: trid, trait_args: args, trait_path },
            data_enum: false,
            copy: false,
            clone: wrap == DynWrap::Arc,
            debug: false,
            display: false,
            eq: false,
            default: false,
            sync: false,
            from_str_ref: false,
            deref_str: false,
            iter_item: None,
            inherent: vec![],
            trait_impls: vec![],
        });
        Some(ti)
    }

    fn dyn_type_for(&mut self, t: &Ty) -> Option<(usize, String, String, bool)> {
        let Ty::Path(p) = t else { return None };
        let wrap = match self.std_name(p.id) {
            Some("Box") => DynWrap::Box,
            Some("Arc") => DynWrap::Arc,
            _ => return None,
        };
        let Some(Ty::Dyn(ts)) = p.args.first() else { return None };
        let ti = self.ensure_dyn_type(wrap, ts)?;
        let info = &self.types[ti];
        Some((ti, info.zname.clone(), self.handle_rty(info, "'static"), info.clone))
    }

    fn prim_arg(&self, p: &str) -> Option<Conv> {
        if p == "char" {
            return Some(Conv::new("uint32_t", "u32", "::std::char::from_u32($).unwrap_or('\\u{fffd}')"));
        }
        prim_z(p).map(|(z, f)| Conv::new(z, f, "$"))
    }

    // Z value -> Rust argument. `nested`: inside Option/slice, where a handle
    // cannot be consumed.
    fn arg(&mut self, t: &Ty, nested: bool, d: usize) -> Result<Conv, String> {
        let x = format!("x{}", d);
        match t {
            Ty::Prim(p) => self.prim_arg(p).ok_or_else(|| format!("unsupported type `{}`", p)),
            Ty::Array(e, Some(n)) => match &**e {
                Ty::Prim(p) if array_prim(t).is_some() => {
                    let (z, f) = prim_z(p).unwrap();
                    Ok(Conv::new(format!("const {}[:]", z), format!("ZSlice<{}>", f), format!("zarr::<{}, {}>(zsl($))", f, n)))
                }
                _ => Err(format!("unsupported type `{}`", show(t))),
            },
            Ty::Ref(m, i) => match &**i {
                Ty::Prim(p) if p == "str" && !m => Ok(Conv::new("str", "ZStr", "zs($)")),
                Ty::Array(..) if !m => self.arg(i, nested, d).map(|c| Conv::new(c.z, c.ffi, format!("&{}", c.code))),
                Ty::Prim(_) if !m => self.arg(i, nested, d).map(|c| Conv::new(c.z, c.ffi, format!("&{}", c.code))),
                Ty::Slice(e) => {
                    if let Ty::Prim(p) = &**e {
                        if let Some((z, f)) = prim_z(p) {
                            return Ok(if *m {
                                Conv::new(format!("{}[:]", z), format!("ZSliceMut<{}>", f), "zslm($)")
                            } else {
                                Conv::new(format!("const {}[:]", z), format!("ZSlice<{}>", f), "zsl($)")
                            });
                        }
                    }
                    if let Some(ti) = self.local_type(e) {
                        if matches!(ti.kind, Kind::CStruct(_)) {
                            let zt = ti.zname.clone();
                            let rt = self.handle_rty(ti, "'static");
                            return Ok(if *m {
                                Conv::new(format!("@{}[:]", zt), format!("ZSliceMut<{}>", rt), "zslm($)")
                            } else {
                                Conv::new(format!("const @{}[:]", zt), format!("ZSlice<{}>", rt), "zsl($)")
                            });
                        }
                    }
                    if *m {
                        return Err("mutable slices of non-primitive values are not supported".into());
                    }
                    let c = self.arg(e, true, d + 1)?;
                    Ok(Conv::new(
                        format!("const {}[:]", c.z),
                        format!("ZSlice<{}>", c.ffi),
                        format!("&zsl($).iter().map(|{x}| {{ let {x} = *{x}; {} }}).collect::<::std::vec::Vec<_>>()[..]", c.apply(&x)),
                    ))
                }
                Ty::Path(_) if self.std_is(i, "String") && !m => Ok(Conv::new("str", "ZStr", "&zs($).to_owned()")),
                Ty::Path(_) if self.std_is(i, "String") => Ok(Conv::new("string::String *", "*mut ZString", "&mut ZStringMut::new($).s")),
                Ty::Path(p) if self.std_is(i, "Vec") && *m => match p.args.first() {
                    Some(Ty::Prim(pr)) if prim_z(pr).is_some() => {
                        let (z, f) = prim_z(pr).unwrap();
                        Ok(Conv::new(format!("vec::Vec<{}> *", z), format!("*mut ZVec<{}>", f), "&mut ZVecMut::new($).v"))
                    }
                    _ => Err("only vectors of primitive values can be passed by `&mut`".into()),
                },
                Ty::Path(_) if self.std_is(i, "Path") || self.std_is(i, "OsStr") => {
                    let n = self.std_name(match &**i { Ty::Path(p) => p.id, _ => -1 }).unwrap_or("Path");
                    let path = if n == "Path" { "::std::path::Path" } else { "::std::ffi::OsStr" };
                    Ok(Conv::new("str", "ZStr", format!("{}::new(zs($))", path)))
                }
                Ty::Path(p) if self.std_is(i, "Vec") && !m => {
                    let inner = Ty::Ref(false, Box::new(Ty::Slice(Box::new(p.args.first().cloned().ok_or("Vec without type")?))));
                    let c = self.arg(&inner, nested, d)?;
                    Ok(Conv::new(c.z, c.ffi, format!("&({}).to_vec()", c.code)))
                }
                Ty::Path(_) => {
                    let ti = self.local_type(i).ok_or_else(|| format!("unsupported type `{}`", show(t)))?;
                    match &ti.kind {
                        Kind::CEnum(_) => {
                            if *m {
                                return Err("mutable references to enums are not supported".into());
                            }
                            Ok(Conv::new(format!("@{}", ti.zname), "::std::ffi::c_int", format!("&{}_from($)", self.conv_fn(ti))))
                        }
                        Kind::CStruct(_) => {
                            let rt = self.handle_rty(ti, "'static");
                            if *m {
                                Ok(Conv::new(format!("@{} *", ti.zname), format!("*mut {}", rt), "unsafe { &mut *$ }"))
                            } else {
                                Ok(Conv::new(format!("const @{} *", ti.zname), format!("*const {}", rt), "unsafe { &*$ }"))
                            }
                        }
                        Kind::Handle | Kind::DynHandle { .. } => {
                            let f = if *m { "zmut" } else { "zref" };
                            Ok(Conv::new(format!("@{}", ti.zname), "ZHandle", format!("{}::<{}>($)", f, self.handle_rty(ti, "'static"))))
                        }
                    }
                }
                _ => Err(format!("unsupported type `{}`", show(t))),
            },
            Ty::Path(p) => {
                if let Some((_ti, zt, rt, is_clone)) = self.dyn_type_for(t) {
                    return Ok(if nested {
                        if !is_clone {
                            return Err(format!("{} cannot be passed by value here (not Clone)", zt));
                        }
                        Conv::new(format!("@{}", zt), "ZHandle", format!("::std::clone::Clone::clone(zref::<{}>($))", rt))
                    } else {
                        let f = if is_clone { "ztake_clone" } else { "ztake" };
                        Conv::new(format!("@{} *", zt), "*mut ZHandle", format!("{}::<{}>($)", f, rt))
                    });
                }
                if let Some(ti) = self.local_type(t) {
                    let rt = self.handle_rty(ti, "'static");
                    return Ok(match &ti.kind {
                        Kind::CEnum(_) => Conv::new(format!("@{}", ti.zname), "::std::ffi::c_int", format!("{}_from($)", self.conv_fn(ti))),
                        Kind::CStruct(_) => Conv::new(format!("@{}", ti.zname), rt, "$"),
                        Kind::Handle | Kind::DynHandle { .. } if ti.from_str_ref && ti.deref_str => Conv::new("str", "ZStr", format!("<{} as ::std::convert::From<&str>>::from(zs($))", rt)),
                        Kind::Handle | Kind::DynHandle { .. } if ti.copy => Conv::new(format!("@{}", ti.zname), "ZHandle", format!("*zref::<{}>($)", rt)),
                        Kind::Handle | Kind::DynHandle { .. } if nested => {
                            if !ti.clone {
                                return Err(format!("{} cannot be passed by value here (not Clone)", ti.rname));
                            }
                            Conv::new(format!("@{}", ti.zname), "ZHandle", format!("::std::clone::Clone::clone(zref::<{}>($))", rt))
                        }
                        Kind::Handle | Kind::DynHandle { .. } => {
                            let f = if ti.clone { "ztake_clone" } else { "ztake" };
                            Conv::new(format!("@{} *", ti.zname), "*mut ZHandle", format!("{}::<{}>($)", f, rt))
                        }
                    });
                }
                match self.std_name(p.id) {
                    Some("String") => Ok(Conv::new("str", "ZStr", "zs($).to_owned()")),
                    Some("Box") if p.args.first() == Some(&Ty::Prim("str".into())) => Ok(Conv::new("str", "ZStr", "::std::boxed::Box::<str>::from(zs($))")),
                    Some("Cow") if p.args.first() == Some(&Ty::Prim("str".into())) => Ok(Conv::new("str", "ZStr", "::std::borrow::Cow::Borrowed(zs($))")),
                    Some("PathBuf") => Ok(Conv::new("str", "ZStr", "::std::path::PathBuf::from(zs($))")),
                    Some("Vec") => {
                        let e = p.args.first().ok_or("Vec without type")?;
                        if let Ty::Prim(pr) = e {
                            if let Some((z, f)) = prim_z(pr) {
                                return Ok(Conv::new(format!("const {}[:]", z), format!("ZSlice<{}>", f), "zsl($).to_vec()"));
                            }
                        }
                        let c = self.arg(e, true, d + 1)?;
                        Ok(Conv::new(
                            format!("const {}[:]", c.z),
                            format!("ZSlice<{}>", c.ffi),
                            format!("zsl($).iter().map(|{x}| {{ let {x} = *{x}; {} }}).collect::<::std::vec::Vec<_>>()", c.apply(&x)),
                        ))
                    }
                    Some("Option") => {
                        let e = p.args.first().ok_or("Option without type")?;
                        let c = self.arg(e, true, d + 1)?;
                        if c.z.ends_with('*') {
                            return Err("optional consumed handles are not supported".into());
                        }
                        Ok(Conv::new(
                            format!("option<{}>", c.z),
                            format!("ZOption<{}>", c.ffi),
                            format!("zopt($).map(|{x}| {})", c.apply(&x)),
                        ))
                    }
                    Some("Range") if p.args.first() == Some(&Ty::Prim("usize".into())) => {
                        Ok(Conv::new("(size_t, size_t)", "ZTup2<usize, usize>", "{ let r = $; r.a..r.b }"))
                    }
                    _ => Err(format!("unsupported type `{}`", show(t))),
                }
            }
            Ty::Closure(ins, out) => {
                let mut zargs = vec![];
                let mut fargs = vec!["*mut ::std::ffi::c_void".to_string()];
                let mut params = vec![];
                let mut call = vec!["f.env".to_string()];
                for (i, a) in ins.iter().enumerate() {
                    let c = self.ret(a, d + 1).map_err(|e| format!("closure argument: {}", e))?;
                    let rt = self.rty(a).ok_or("closure argument type cannot be spelled")?;
                    zargs.push(c.z.clone());
                    fargs.push(c.ffi.clone());
                    params.push(format!("p{}: {}", i, rt));
                    call.push(c.apply(&format!("p{}", i)));
                }
                let r = self.zret(out)?;
                let ffi_ret = if r.ffi.is_empty() { String::new() } else { format!(" -> {}", r.ffi) };
                let body = r.apply(&format!("(f.code)({})", call.join(", ")));
                Ok(Conv::new(
                    format!("fn<{}({})>", if r.z.is_empty() { "void".to_string() } else { r.z.clone() }, zargs.join(", ")),
                    format!("ZFn<extern \"C\" fn({}){}>", fargs.join(", "), ffi_ret),
                    format!("{{ let f = $; move |{}| {} }}", params.join(", "), body),
                ))
            }
            Ty::Unit => Err("unit arguments are not supported".into()),
            _ => Err(format!("unsupported type `{}`", show(t))),
        }
    }

    // A Z closure's result -> owned Rust value.
    fn zret(&self, t: &Ty) -> Result<Conv, String> {
        match t {
            Ty::Unit => Ok(Conv::new("", "", "$")),
            Ty::Prim(p) => self.prim_arg(p).ok_or_else(|| format!("unsupported closure result {}", p)),
            _ if self.std_is(t, "String") => Ok(Conv::new("string::String", "ZString", "zstring_take($)")),
            _ => Err(format!("unsupported closure result `{}`", show(t))),
        }
    }

    // Rust value -> Z value.
    fn ret(&mut self, t: &Ty, d: usize) -> Result<Conv, String> {
        let x = format!("x{}", d);
        match t {
            Ty::Unit => Ok(Conv::new("void", "", "$")),
            Ty::Prim(p) if p == "char" => Ok(Conv::new("uint32_t", "u32", "$ as u32")),
            Ty::Prim(p) => prim_z(p).map(|(z, f)| Conv::new(z, f, "$")).ok_or_else(|| format!("unsupported type `{}`", p)),
            Ty::Ref(_, i) => match &**i {
                Ty::Prim(p) if p == "str" => Ok(Conv::new("str", "ZStr", "zstr_of($)")),
                Ty::Prim(_) => self.ret(i, d).map(|c| Conv::new(c.z, c.ffi, c.code.replace('$', "*$"))),
                Ty::Array(..) if array_prim(i).is_some() => {
                    let (z, f) = array_prim(i).unwrap();
                    Ok(Conv::new(format!("const {}[:]", z), format!("ZSlice<{}>", f), format!("zslice_of(zflat::<_, {}>(::std::slice::from_ref($)))", f)))
                }
                Ty::Slice(e) => {
                    if let Ty::Prim(p) = &**e {
                        if let Some((z, f)) = prim_z(p) {
                            return Ok(Conv::new(format!("const {}[:]", z), format!("ZSlice<{}>", f), "zslice_of($)"));
                        }
                    }
                    if let Some((z, f)) = array_prim(e) {
                        return Ok(Conv::new(format!("const {}[:]", z), format!("ZSlice<{}>", f), format!("zslice_of(zflat::<_, {}>($))", f)));
                    }
                    if let Some(ti) = self.local_type(e) {
                        if matches!(ti.kind, Kind::CStruct(_)) {
                            let zt = ti.zname.clone();
                            let rt = self.handle_rty(ti, "'static");
                            return Ok(Conv::new(format!("const @{}[:]", zt), format!("ZSlice<{}>", rt), "zslice_of($)"));
                        }
                    }
                    let c = self.ret(&Ty::Ref(false, e.clone()), d + 1)?;
                    Ok(Conv::new(
                        format!("vec::Vec<{}>", c.z),
                        format!("ZVec<{}>", c.ffi),
                        format!("zvec($.iter().map(|{x}| {}).collect())", c.apply(&x)),
                    ))
                }
                Ty::Tuple(v) => {
                    let parts = v.iter().map(|e| self.ret(&Ty::Ref(false, Box::new(e.clone())), d + 1)).collect::<Result<Vec<_>, _>>()?;
                    self.tuple_ret(&parts, &x, true)
                }
                _ if self.is_str_like(i) => Ok(Conv::new("str", "ZStr", "zstr_of(&**$)")),
                Ty::Path(p) => {
                    if let Some(ti) = self.local_type(i) {
                        return Ok(match ti.kind {
                            Kind::CEnum(_) => Conv::new(format!("@{}", ti.zname), "::std::ffi::c_int", format!("{}_to(*$)", self.conv_fn(ti))),
                            Kind::CStruct(_) => Conv::new(format!("@{}", ti.zname), self.handle_rty(ti, "'static"), "*$"),
                            Kind::Handle | Kind::DynHandle { .. } => Conv::new(format!("@{}", ti.zname), "ZHandle", "zborrow($)"),
                        });
                    }
                    match self.std_name(p.id) {
                        Some("Vec") => {
                            let e = p.args.first().ok_or("Vec without type")?;
                            self.ret(&Ty::Ref(false, Box::new(Ty::Slice(Box::new(e.clone())))), d)
                        }
                        Some("Option") => {
                            let e = p.args.first().ok_or("Option without type")?;
                            let c = self.ret(&Ty::Ref(false, Box::new(e.clone())), d + 1)?;
                            Ok(Conv::new(
                                format!("option<{}>", c.z),
                                format!("ZOption<{}>", c.ffi),
                                format!("match $ {{ Some({x}) => ZOption::some({}), None => ZOption::none() }}", c.apply(&x)),
                            ))
                        }
                        Some("PathBuf") | Some("Path") => Ok(Conv::new("str", "ZStr", "zstr_of($.to_str().unwrap_or(\"\"))")),
                        _ => Err(format!("unsupported type `{}`", show(t))),
                    }
                }
                _ => Err(format!("unsupported type `{}`", show(t))),
            },
            Ty::Array(..) if array_prim(t).is_some() => {
                let (z, f) = array_prim(t).unwrap();
                Ok(Conv::new(format!("vec::Vec<{}>", z), format!("ZVec<{}>", f), format!("zvec(zflat::<_, {}>(::std::slice::from_ref(&$)).to_vec())", f)))
            }
            Ty::Tuple(v) => {
                let parts = v.iter().map(|e| self.ret(e, d + 1)).collect::<Result<Vec<_>, _>>()?;
                self.tuple_ret(&parts, &x, false)
            }
            _ if self.is_str_like(t) => Ok(Conv::new("string::String", "ZString", "zstring(&*$)")),
            Ty::Path(p) => {
                if let Some((_ti, zt, _rt, _cl)) = self.dyn_type_for(t) {
                    return Ok(Conv::new(format!("@{}", zt), "ZHandle", "zbox($)"));
                }
                if let Some(ti) = self.local_type(t) {
                    return Ok(match ti.kind {
                        Kind::CEnum(_) => Conv::new(format!("@{}", ti.zname), "::std::ffi::c_int", format!("{}_to($)", self.conv_fn(ti))),
                        Kind::CStruct(_) => Conv::new(format!("@{}", ti.zname), self.handle_rty(ti, "'static"), "$"),
                        Kind::Handle | Kind::DynHandle { .. } => Conv::new(format!("@{}", ti.zname), "ZHandle", "zbox($)"),
                    });
                }
                match self.std_name(p.id) {
                    Some("Vec") => {
                        let e = p.args.first().ok_or("Vec without type")?;
                        if let Ty::Prim(pr) = e {
                            if let Some((z, f)) = prim_z(pr) {
                                return Ok(Conv::new(format!("vec::Vec<{}>", z), format!("ZVec<{}>", f), "zvec($)"));
                            }
                        }
                        if let Some((z, f)) = array_prim(e) {
                            return Ok(Conv::new(format!("vec::Vec<{}>", z), format!("ZVec<{}>", f), format!("zvec(zflat::<_, {}>(&$).to_vec())", f)));
                        }
                        let c = self.ret(e, d + 1)?;
                        Ok(Conv::new(
                            format!("vec::Vec<{}>", c.z),
                            format!("ZVec<{}>", c.ffi),
                            format!("zvec($.into_iter().map(|{x}| {}).collect())", c.apply(&x)),
                        ))
                    }
                    Some("Option") => {
                        let e = p.args.first().ok_or("Option without type")?;
                        let c = self.ret(e, d + 1)?;
                        if c.ffi.is_empty() {
                            return Err("Option<()> is not supported".into());
                        }
                        Ok(Conv::new(
                            format!("option<{}>", c.z),
                            format!("ZOption<{}>", c.ffi),
                            format!("match $ {{ Some({x}) => ZOption::some({}), None => ZOption::none() }}", c.apply(&x)),
                        ))
                    }
                    Some("Result") => {
                        let e = p.args.first().ok_or("Result without type")?;
                        let c = self.ret(e, d + 1)?;
                        if c.ffi.is_empty() {
                            return Ok(Conv::new(
                                "result<void>",
                                "ZResultUnit",
                                "match $ { Ok(_) => ZResultUnit { error: 0, errmsg: ::std::ptr::null() }, Err(e) => ZResultUnit { error: 1, errmsg: zerrmsg!(&e) } }",
                            ));
                        }
                        Ok(Conv::new(
                            format!("result<{}>", c.z),
                            format!("ZResult<{}>", c.ffi),
                            format!("match $ {{ Ok({x}) => ZResult::ok({}), Err(e) => ZResult::err(zerrmsg!(&e)) }}", c.apply(&x)),
                        ))
                    }
                    Some("Cow") | Some("Box") if matches!(p.args.first(), Some(Ty::Slice(e)) if matches!(&**e, Ty::Prim(pr) if prim_z(pr).is_some())) => {
                        let Some(Ty::Slice(e)) = p.args.first() else { unreachable!() };
                        let Ty::Prim(pr) = &**e else { unreachable!() };
                        let (z, f) = prim_z(pr).unwrap();
                        Ok(Conv::new(format!("vec::Vec<{}>", z), format!("ZVec<{}>", f), "zvec($.to_vec())"))
                    }
                    Some("Box") => {
                        let e = p.args.first().ok_or("Box without type")?;
                        let ti = self.local_type(e).ok_or("unsupported Box type")?;
                        if !matches!(ti.kind, Kind::Handle) {
                            return Err("unsupported Box type".into());
                        }
                        Ok(Conv::new(format!("@{}", ti.zname), "ZHandle", "zbox(*$)"))
                    }
                    Some("Range") if p.args.first() == Some(&Ty::Prim("usize".into())) => {
                        Ok(Conv::new("(size_t, size_t)", "ZTup2<usize, usize>", "{ let r = $; ZTup2 { a: r.start, b: r.end } }"))
                    }
                    Some("PathBuf") => Ok(Conv::new("string::String", "ZString", "zstring(&$.to_string_lossy())")),
                    _ => Err(format!("unsupported type `{}`", show(t))),
                }
            }
            _ => Err(format!("unsupported type `{}`", show(t))),
        }
    }

    fn tuple_ret(&self, parts: &[Conv], x: &str, by_ref: bool) -> Result<Conv, String> {
        if parts.len() > 4 || parts.iter().any(|c| c.ffi.is_empty()) {
            return Err("unsupported tuple".into());
        }
        let names = ["a", "b", "c", "d"];
        let fields = parts
            .iter()
            .enumerate()
            .map(|(i, c)| format!("{}: {}", names[i], c.apply(&format!("{}{}.{}", if by_ref { "&" } else { "" }, x, i))))
            .collect::<Vec<_>>();
        Ok(Conv::new(
            format!("({})", parts.iter().map(|c| c.z.clone()).collect::<Vec<_>>().join(", ")),
            format!("ZTup{}<{}>", parts.len(), parts.iter().map(|c| c.ffi.clone()).collect::<Vec<_>>().join(", ")),
            format!("{{ let {x} = $; ZTup{} {{ {} }} }}", parts.len(), fields.join(", ")),
        ))
    }

    fn conv_fn(&self, ti: &TypeInfo) -> String {
        format!("zcrs_conv_{}", ti.zname)
    }

    // ------------------------------------------------ generics

    // Resolves a type written in a `[rust.ALIAS]` instantiation.
    fn config_ty(&self, text: &str, scope: &[String]) -> Result<Ty, String> {
        let mut p = TyText { s: text.as_bytes(), i: 0, scope };
        let t = p.ty(self)?;
        p.ws();
        if p.i != p.s.len() {
            return Err(format!("unexpected `{}` in `{}`", &text[p.i..], text));
        }
        Ok(self.norm(&t, 0))
    }

    // A bare type name resolves in `scope` (the item's module) first.
    fn config_path(&self, segs: &[String], args: Vec<Ty>, scope: &[String]) -> Result<Ty, String> {
        let one = |n: usize| -> Result<Ty, String> {
            if args.len() == n { Ok(args[0].clone()) } else { Err(format!("`{}` takes {} type argument(s)", segs.join("::"), n)) }
        };
        if segs.len() == 1 {
            let n = segs[0].as_str();
            if n == "str" || n == "bool" || n == "char" || prim_z(n).is_some() {
                return Ok(Ty::Prim(n.to_string()));
            }
            match n {
                "String" => return Ok(self.string_ty()),
                "Vec" => return Ok(self.vec_ty(one(1)?)),
                "Option" => {
                    return Ok(Ty::Path(Box::new(PathTy { id: self.option_id(), name: "Option".into(), args: vec![one(1)?], binds: vec![], paren: None })))
                }
                _ => {}
            }
        }
        let mut found: Vec<usize> = (0..self.types.len())
            .filter(|ti| {
                let mut full = self.tmod(*ti);
                full.push(self.types[*ti].rname.clone());
                full == segs || (segs.len() == 1 && self.types[*ti].rname == segs[0])
            })
            .collect();
        if found.len() > 1 {
            let local: Vec<usize> = found.iter().copied().filter(|ti| self.tmod(*ti) == scope).collect();
            if local.len() == 1 {
                found = local;
            }
        }
        let found: Vec<&TypeInfo> = found.iter().map(|ti| &self.types[*ti]).collect();
        match found.len() {
            1 => Ok(Ty::Path(Box::new(PathTy { id: found[0].id, name: found[0].rname.clone(), args, binds: vec![], paren: None }))),
            0 => {
                // Also resolve uninstantiated generic types (`Complex<f32>`) in `[rust.ALIAS]`.
                let mut gfound: Vec<(i64, Vec<String>, String)> = self
                    .generic_types
                    .iter()
                    .filter(|(_, p, n, _)| {
                        let mut full = p.clone();
                        full.push(n.clone());
                        full == segs || (segs.len() == 1 && n == &segs[0])
                    })
                    .map(|(id, p, n, _)| (*id, p.clone(), n.clone()))
                    .collect();
                if gfound.len() > 1 {
                    let local: Vec<_> = gfound.iter().cloned().filter(|(_, p, _)| p == scope).collect();
                    if local.len() == 1 {
                        gfound = local;
                    }
                }
                if gfound.len() == 1 {
                    let (id, _, name) = gfound.remove(0);
                    Ok(Ty::Path(Box::new(PathTy { id, name, args, binds: vec![], paren: None })))
                } else {
                    Err(format!("unknown type `{}`", segs.join("::")))
                }
            }
            _ => Err(format!("`{}` is ambiguous; qualify it with its module path", segs.join("::"))),
        }
    }

    fn string_ty(&self) -> Ty {
        for cidx in 0..self.crates.len() {
            for (k, p) in self.crates[cidx].paths.iter() {
                if p.get("kind").s() == "struct" {
                    let segs: Vec<&str> = p.get("path").arr().iter().map(|x| x.s()).collect();
                    if segs == ["alloc", "string", "String"] {
                        return Ty::Path(Box::new(PathTy { id: gid(cidx, k.parse().unwrap_or(-1)), name: "String".into(), args: vec![], binds: vec![], paren: None }));
                    }
                }
            }
        }
        Ty::Other("String".into())
    }

    fn vec_ty(&self, item: Ty) -> Ty {
        for cidx in 0..self.crates.len() {
            for (k, p) in self.crates[cidx].paths.iter() {
                if p.get("kind").s() == "struct" {
                    let segs: Vec<&str> = p.get("path").arr().iter().map(|x| x.s()).collect();
                    if segs == ["alloc", "vec", "Vec"] {
                        return Ty::Path(Box::new(PathTy { id: gid(cidx, k.parse().unwrap_or(-1)), name: "Vec".into(), args: vec![item], binds: vec![], paren: None }));
                    }
                }
            }
        }
        Ty::Other("Vec".into())
    }

    // ------------------------------------------------ emission

    fn sym(&mut self, base: &str) -> String {
        let clean: String = base.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
        let mut s = format!("zcrs_{}_{}", self.alias, clean);
        let mut k = 1;
        while !self.syms.insert(s.clone()) {
            k += 1;
            s = format!("zcrs_{}_{}_{}", self.alias, clean, k);
        }
        s
    }

    // Emits one function or method. `owner`: (type index, trait path for
    // qualified calls). `sig_self`: what `Self` means.
    fn emit_fn(&mut self, owner: Option<(usize, Option<String>)>, fid: i64, zname: &str, module: &[String], rcall: &str, used: &mut HashSet<String>) {
        let Some(it) = self.item(fid) else { return };
        let cidx = cid_of(fid);
        let f = it.get("inner").get("function");
        let note_mod = match &owner {
            Some((ti, _)) => self.tmod(*ti),
            None => module.to_vec(),
        };
        let desc = match &owner {
            Some((ti, _)) => format!("{}::{}", self.types[*ti].rname, it.get("name").s()),
            None => it.get("name").s().to_string(),
        };
        if f.get("header").get("is_unsafe").b() {
            return self.skip(&note_mod, &desc, "unsafe");
        }
        if f.get("header").get("is_async").b() {
            return self.skip(&note_mod, &desc, "async");
        }
        let gens = f.get("generics");
        let mut bounds = generic_bounds(gens, cidx);
        let mut self_map = HashMap::new();
        if let Some((ti, _)) = &owner {
            let t = &self.types[*ti];
            self_map.extend(self.cur_map.clone());
            self_map.insert("Self".to_string(), Ty::Path(Box::new(PathTy { id: t.id, name: t.rname.clone(), args: t.type_args.clone(), binds: vec![], paren: None })));
        }
        let mut inputs: Vec<(String, Ty)> = vec![];
        let mut implc = 0;
        for inp in f.get("sig").get("inputs").arr() {
            let a = inp.arr();
            if a.len() != 2 {
                return;
            }
            let mut t = subst(&parse_ty(&a[1], cidx), &self_map);
            if let Ty::Impl(b) = &t {
                let g = format!("__impl{}", implc);
                implc += 1;
                bounds.insert(g.clone(), b.clone());
                t = Ty::Gen(g);
            }
            inputs.push((a[0].s().to_string(), self.norm(&t, 0)));
        }
        let out_j = f.get("sig").get("output");
        let output = if out_j.is_null() { Ty::Unit } else { self.norm(&subst(&parse_ty(out_j, cidx), &self_map), 0) };
        if matches!(output, Ty::Impl(_)) {
            return self.skip(&note_mod, &desc, "returns `impl Trait`");
        }
        // Instantiate type generics.
        let mut gnames: Vec<String> = gens
            .get("params")
            .arr()
            .iter()
            .filter(|g| g.get("kind").tag().0 == "type" && !g.get("kind").get("type").get("is_synthetic").b())
            .map(|g| g.get("name").s().to_string())
            .collect();
        for i in 0..implc {
            gnames.push(format!("__impl{}", i));
        }
        if gnames.is_empty() {
            if inputs.iter().any(|(_, t)| has_gen(t)) || has_gen(&output) {
                return self.skip(&note_mod, &desc, "uses a generic parameter of its type");
            }
            if let Err(e) = self.emit_one(&owner, &inputs, &output, zname, module, rcall, &desc, used) {
                self.skip(&note_mod, &desc, &e);
            }
            return;
        }
        // Generic items are bridged only for the instantiations listed in the
        // dependency's `[rust.ALIAS]` section.
        // Keyed by the item's path from the crate root, e.g. `bytes::Regex::replace_all`.
        let full = {
            let mut v = note_mod.clone();
            v.push(desc.clone());
            v.join("::")
        };
        let key = full.clone();
        let Some(list) = self.inst.get(&key).cloned() else {
            let ps: Vec<String> = gnames
                .iter()
                .map(|g| {
                    let b: Vec<String> = bounds.get(g).map(|v| v.iter().map(|p| p.name.clone()).collect()).unwrap_or_default();
                    let n = if g.starts_with("__impl") { "impl".to_string() } else { g.clone() };
                    if b.is_empty() { n } else { format!("{}: {}", n, b.join(" + ")) }
                })
                .collect();
            return self.skip(&note_mod, &desc, &format!("generic over <{}>; list concrete types as `{} = ...` under [rust.{}]", ps.join(", "), full, self.alias));
        };
        self.inst_used.insert(key);
        for inst in list {
            let parts = split_top(&inst, ',');
            if parts.len() != gnames.len() {
                self.skip(&note_mod, &desc, &format!("instantiation `{}` gives {} type(s) for {} generic parameter(s)", inst, parts.len(), gnames.len()));
                continue;
            }
            let mut m = HashMap::new();
            let mut bad = None;
            for (g, t) in gnames.iter().zip(&parts) {
                match self.config_ty(t, &note_mod) {
                    Ok(ty) => {
                        m.insert(g.clone(), ty);
                    }
                    Err(e) => bad = Some(e),
                }
            }
            if let Some(e) = bad {
                self.skip(&note_mod, &desc, &format!("instantiation `{}`: {}", inst, e));
                continue;
            }
            let sub = |t: &Ty| subst(&subst(t, &m), &m);
            let ins: Vec<(String, Ty)> = inputs.iter().map(|(n, t)| (n.clone(), sub(t))).collect();
            let out = sub(&output);
            if ins.iter().any(|(_, t)| has_gen(t)) || has_gen(&out) {
                self.skip(&note_mod, &desc, &format!("instantiation `{}` leaves a generic parameter unresolved", inst));
                continue;
            }
            if let Err(e) = self.emit_one(&owner, &ins, &out, zname, module, rcall, &desc, used) {
                self.skip(&note_mod, &desc, &format!("instantiation `{}`: {}", inst, e));
            }
        }
    }

    fn emit_one(
        &mut self,
        owner: &Option<(usize, Option<String>)>,
        ins: &[(String, Ty)],
        out: &Ty,
        zname: &str,
        module: &[String],
        rcall: &str,
        desc: &str,
        used: &mut HashSet<String>,
    ) -> Result<(), String> {
        let mut rparams = vec![];
        let mut rargs = vec![];
        let mut zparams = vec![];
        let mut zfwd = vec![];
        let mut proto = vec![];
        let mut method = false;
        let mut zsig = vec![];
        for (i, (name, t)) in ins.iter().enumerate() {
            if i == 0 && name == "self" {
                let (ti, _) = owner.as_ref().ok_or("self without type")?;
                let tinfo = &self.types[*ti];
                if matches!(tinfo.kind, Kind::CEnum(_)) {
                    return Err("methods on fieldless enums are not supported".into());
                }
                let rt = self.handle_rty(tinfo, "'static");
                let zname_t = tinfo.zname.clone();
                let is_copy = tinfo.copy;
                let is_clone = tinfo.clone;
                let kind = tinfo.kind.clone();
                method = true;
                match kind {
                    Kind::CStruct(_) => match t {
                        Ty::Ref(m, _) => {
                            rparams.push(format!("h: {} {}", if *m { "*mut" } else { "*const" }, rt));
                            rargs.push(format!("unsafe {{ &{}*h }}", if *m { "mut " } else { "" }));
                            proto.push(format!("{}{} *self_", if *m { "" } else { "const " }, format!("@{}", zname_t)));
                            zfwd.push("self".to_string());
                        }
                        _ => {
                            rparams.push(format!("h: {}", rt));
                            rargs.push("h".to_string());
                            proto.push(format!("@{} self_", zname_t));
                            zfwd.push("*self".to_string());
                        }
                    },
                    Kind::DynHandle { wrap, .. } => match t {
                        Ty::Ref(true, _) => {
                            if wrap == DynWrap::Arc {
                                return Err("cannot mutably borrow `Arc<dyn Trait>`".into());
                            }
                            rparams.push("h: ZHandle".to_string());
                            rargs.push(format!("&mut **zmut::<{}>(h)", rt));
                            proto.push(format!("@{} self_", zname_t));
                            zfwd.push("*self".to_string());
                        }
                        Ty::Ref(false, _) => {
                            rparams.push("h: ZHandle".to_string());
                            rargs.push(format!("&**zref::<{}>(h)", rt));
                            proto.push(format!("@{} self_", zname_t));
                            zfwd.push("*self".to_string());
                        }
                        _ => return Err("by-value `self` on trait object is not supported".into()),
                    },
                    _ => match t {
                        Ty::Ref(m, _) => {
                            rparams.push("h: ZHandle".to_string());
                            rargs.push(format!("{}::<{}>(h)", if *m { "zmut" } else { "zref" }, rt));
                            proto.push(format!("@{} self_", zname_t));
                            zfwd.push("*self".to_string());
                        }
                        _ if is_copy => {
                            rparams.push("h: ZHandle".to_string());
                            rargs.push(format!("*zref::<{}>(h)", rt));
                            proto.push(format!("@{} self_", zname_t));
                            zfwd.push("*self".to_string());
                        }
                        _ => {
                            rparams.push("h: *mut ZHandle".to_string());
                            rargs.push(format!("{}::<{}>(h)", if is_clone { "ztake_clone" } else { "ztake" }, rt));
                            proto.push(format!("@{} *self_", zname_t));
                            zfwd.push("self".to_string());
                        }
                    },
                }
                continue;
            }
            let c = self.arg(t, false, 0).map_err(|e| format!("parameter `{}`: {}", name, e))?;
            let pn = format!("p_{}", zid(name).trim_end_matches('_'));
            let pn = if pn == "p_" { format!("p{}", i) } else { pn };
            rparams.push(format!("a{}: {}", i, c.ffi));
            rargs.push(c.apply(&format!("a{}", i)));
            proto.push(format!("{} {}", c.z, pn));
            zparams.push(format!("{} {}", c.z, pn));
            zsig.push(c.z.clone());
            zfwd.push(pn);
        }
        let r = self.ret(out, 0).map_err(|e| format!("return: {}", e))?;
        let key = format!("{}({})", zname, zsig.join(","));
        if used.contains(&key) {
            return Err("an overload with the same Z signature already exists".into());
        }
        let base = match owner {
            Some((ti, _)) => format!("{}_{}", self.types[*ti].zname, zname),
            None => format!("{}_{}", module.join("_"), zname),
        };
        let sym = self.sym(&base);
        let ret_ffi = if r.ffi.is_empty() { String::new() } else { format!(" -> {}", r.ffi) };
        let call = format!("{}({})", rcall, rargs.join(", "));
        let mut rust = String::new();
        let _ = writeln!(rust, "#[no_mangle]\npub extern \"C\" fn {}({}){} {{", sym, rparams.join(", "), ret_ffi);
        if r.ffi.is_empty() {
            let _ = writeln!(rust, "    let _ = {};\n}}", call);
        } else {
            let _ = writeln!(rust, "    let r = {};\n    {}\n}}", call, r.apply("r"));
        }
        let zret = if r.z.is_empty() { "void".to_string() } else { r.z.clone() };
        let mut z = String::new();
        let _ = writeln!(z, "{} c::{}({});", zret, sym, proto.join(", "));
        let ret_kw = if zret == "void" { "" } else { "return " };
        match owner {
            Some((ti, _)) => {
                let zt = &self.types[*ti].zname;
                let st = if method { "" } else { "static " };
                let _ = writeln!(z, "{}{} {}::{}({}) {{ {}c::{}({}); }}", st, zret, zt, zname, zparams.join(", "), ret_kw, sym, zfwd.join(", "));
            }
            None => {
                let _ = writeln!(z, "{} {}({}) {{ {}c::{}({}); }}", zret, zname, zparams.join(", "), ret_kw, sym, zfwd.join(", "));
            }
        }
        used.insert(key);
        let module = if owner.is_some() { vec![] } else { module.to_vec() };
        self.units.push(Unit { module, desc: desc.to_string(), rust, z });
        Ok(())
    }

    // The module a type is declared in, for its skip notes.
    fn tmod(&self, ti: usize) -> Vec<String> {
        let segs: Vec<String> = self.types[ti].rpath.trim_start_matches("::").split("::").skip(1).map(String::from).collect();
        segs[..segs.len() - 1].to_vec()
    }

    fn skip(&mut self, module: &[String], desc: &str, why: &str) {
        let m = self.mods.entry(module.to_vec()).or_default();
        m.skipped.push(format!("{}: {}", desc, why));
    }

    // A thunk with a fixed body (special methods, accessors).
    fn emit_special(&mut self, ti: usize, zname: &str, zret: &str, ffi_ret: &str, zparams: &[(&str, &str)], rparams: &str, body: &str, method: bool, used: &mut HashSet<String>) {
        let key = format!("{}({})", zname, zparams.iter().map(|p| p.0).collect::<Vec<_>>().join(","));
        if used.contains(&key) {
            return;
        }
        used.insert(key);
        let t = &self.types[ti];
        let zt = t.zname.clone();
        let sym = self.sym(&format!("{}_{}", zt, zname));
        let mut rust = String::new();
        let rr = if ffi_ret.is_empty() { String::new() } else { format!(" -> {}", ffi_ret) };
        let _ = writeln!(rust, "#[no_mangle]\npub extern \"C\" fn {}({}){} {{\n    {}\n}}", sym, rparams, rr, body);
        let mut proto = vec![];
        let mut fwd = vec![];
        if method {
            proto.push(format!("@{} self_", zt));
            fwd.push("*self".to_string());
        }
        for (z, n) in zparams {
            proto.push(format!("{} {}", z, n));
            fwd.push(n.to_string());
        }
        let ps = zparams.iter().map(|(z, n)| format!("{} {}", z, n)).collect::<Vec<_>>().join(", ");
        let ret_kw = if zret == "void" { "" } else { "return " };
        let st = if method { "" } else { "static " };
        let z = format!(
            "{} c::{}({});\n{}{} {}::{}({}) {{ {}c::{}({}); }}\n",
            zret, sym, proto.join(", "), st, zret, zt, zname, ps, ret_kw, sym, fwd.join(", ")
        );
        let desc = format!("{}::{}", self.types[ti].rname, zname);
        self.units.push(Unit { module: vec![], desc, rust, z });
    }

    fn emit_type(&mut self, ti: usize) {
        let t = &self.types[ti];
        let rt = self.handle_rty(t, "'static");
        let zt = t.zname.clone();
        let mut used: HashSet<String> = HashSet::new();
        match t.kind.clone() {
            Kind::CEnum(vars) => {
                let cf = self.conv_fn(t);
                let rpath = t.rpath.clone();
                let mut rust = String::new();
                let _ = writeln!(rust, "fn {}_to(v: {}) -> ::std::ffi::c_int {{\n    match v {{", cf, rt);
                for (i, v) in vars.iter().enumerate() {
                    let _ = writeln!(rust, "        {}::{} => {},", rpath, v, i);
                }
                let _ = writeln!(rust, "        _ => -1,\n    }}\n}}");
                let _ = writeln!(rust, "fn {}_from(v: ::std::ffi::c_int) -> {} {{\n    match v {{", cf, rt);
                for (i, v) in vars.iter().enumerate() {
                    let _ = writeln!(rust, "        {} => {}::{},", i, rpath, v);
                }
                let _ = writeln!(rust, "        _ => unsafe {{ abort() }},\n    }}\n}}");
                let z = format!("enum {} {{ {} }};\n", zt, vars.iter().map(|v| zid(v)).collect::<Vec<_>>().join(", "));
                self.units.push(Unit { module: vec![], desc: format!("enum {}", t.rname), rust, z });
                return;
            }
            Kind::CStruct(fields) => {
                let fdef = fields.iter().map(|(zf, _, zty, _)| format!("{} {};", zty, zf)).collect::<Vec<_>>().join(" ");
                self.units.push(Unit { module: vec![], desc: format!("struct {}", t.rname), rust: String::new(), z: format!("struct {} {{ {} }};\n", zt, fdef) });
                let inherent = self.types[ti].inherent.clone();
                let rpath = format!("<{}>", rt);
                for iid in inherent {
                    let cidx = cid_of(iid);
                    let Some(im) = self.item(iid) else { continue };
                    for x in im.get("inner").get("impl").get("items").arr() {
                        let Some(raw_mid) = x.i() else { continue };
                        let mid = gid(cidx, raw_mid);
                        let Some(m) = self.item(mid) else { continue };
                        if m.get("visibility").s() != "public" {
                            continue;
                        }
                        let name = m.get("name").s().to_string();
                        if m.get("inner").tag().0 == "function" {
                            let call = format!("{}::{}", rpath, name);
                            self.cur_map = self.impl_maps.get(&iid).cloned().unwrap_or_default();
                            self.emit_fn(Some((ti, None)), mid, &zid(&name), &[], &call, &mut used);
                            self.cur_map.clear();
                        }
                    }
                }
                return;
            }
            Kind::DynHandle { wrap, trait_id, trait_args, trait_path } => {
                self.emit_dyn_type(ti, wrap, trait_id, &trait_args, &trait_path, &rt, &zt, &mut used);
                return;
            }
            Kind::Handle => {}
        }
        let (copy, clone, debug, display, eq, default, deref_str, data_enum) = (t.copy, t.clone, t.debug, t.display, t.eq, t.default, t.deref_str, t.data_enum);
        let iter_item = t.iter_item.clone();
        let tid = t.id;
        self.units.push(Unit { module: vec![], desc: format!("struct {}", t.rname), rust: String::new(), z: format!("struct {} {{ void *ptr; bool owned; }};\n", zt) });
        self.emit_special(ti, "free", "void", "", &[], "h: ZHandle", &format!("zdrop::<{}>(h)", rt), true, &mut used);
        // The Z wrapper of `free` also clears the handle.
        if let Some(u) = self.units.last_mut() {
            u.z = u.z.replace("{ c::", "{ if (!self->owned) return; c::").replace("(*self); }", "(*self); self->ptr = null; self->owned = false; }");
        }
        if clone {
            self.emit_special(ti, "clone", &format!("@{}", zt), "ZHandle", &[], "h: ZHandle", &format!("zbox(::std::clone::Clone::clone(zref::<{}>(h)))", rt), true, &mut used);
        }
        if display {
            self.emit_special(ti, "to_string", "string::String", "ZString", &[], "h: ZHandle", &format!("zstring(&::std::string::ToString::to_string(zref::<{}>(h)))", rt), true, &mut used);
        }
        if debug {
            self.emit_special(ti, "debug", "string::String", "ZString", &[], "h: ZHandle", &format!("zstring(&format!(\"{{:?}}\", zref::<{}>(h)))", rt), true, &mut used);
        }
        if deref_str {
            self.emit_special(ti, "as_str", "str", "ZStr", &[], "h: ZHandle", &format!("zstr_of(&**zref::<{}>(h))", rt), true, &mut used);
        }
        if eq {
            let other = format!("@{}", zt);
            self.emit_special(ti, "eq", "bool", "bool", &[(&other, "other")], "h: ZHandle, o: ZHandle", &format!("zref::<{}>(h) == zref::<{}>(o)", rt, rt), true, &mut used);
        }
        if default {
            self.emit_special(ti, "default_", &format!("@{}", zt), "ZHandle", &[], "", &format!("zbox(<{} as ::std::default::Default>::default())", rt), false, &mut used);
        }
        if let Some(item) = iter_item {
            let opt = Ty::Path(Box::new(PathTy { id: self.option_id(), name: "Option".into(), args: vec![item], binds: vec![], paren: None }));
            match self.ret(&opt, 0) {
                Ok(c) => {
                    let body = format!("let r = ::std::iter::Iterator::next(zmut::<{}>(h));\n    {}", rt, c.apply("r"));
                    self.emit_special(ti, "next", &c.z, &c.ffi, &[], "h: ZHandle", &body, true, &mut used);
                }
                Err(e) => self.skip(&self.tmod(ti), &format!("{}::next", self.types[ti].rname), &e),
            }
        }
        // Inherent methods first: they win over trait methods of the same name.
        let inherent = self.types[ti].inherent.clone();
        let rpath = if self.types[ti].defaults.is_empty() && self.types[ti].type_args.is_empty() {
            self.types[ti].rpath.clone()
        } else {
            format!("<{}>", self.handle_rty(&self.types[ti], "'_"))
        };
        let mut assoc = vec![];
        for iid in inherent {
            let cidx = cid_of(iid);
            let Some(im) = self.item(iid) else { continue };
            for x in im.get("inner").get("impl").get("items").arr() {
                let Some(raw_mid) = x.i() else { continue };
                let mid = gid(cidx, raw_mid);
                let Some(m) = self.item(mid) else { continue };
                if m.get("visibility").s() != "public" {
                    continue;
                }
                let name = m.get("name").s().to_string();
                let (k, _) = m.get("inner").tag();
                if k == "function" {
                    let call = format!("{}::{}", rpath, name);
                    self.cur_map = self.impl_maps.get(&iid).cloned().unwrap_or_default();
                    self.emit_fn(Some((ti, None)), mid, &zid(&name), &[], &call, &mut used);
                    self.cur_map.clear();
                } else if k == "assoc_const" {
                    assoc.push((mid, name));
                }
            }
        }
        let names_inherent: HashSet<String> = used.iter().map(|k| k.split('(').next().unwrap_or("").to_string()).collect();
        for (iid, trid) in self.types[ti].trait_impls.clone() {
            let cidx = cid_of(iid);
            let tcidx = cid_of(trid);
            let Some(im) = self.item(iid) else { continue };
            let Some(tr) = self.item(trid) else { continue };
            let tpath = self.traits[&trid].clone();
            let mut methods: Vec<(String, i64)> = vec![];
            for x in im.get("inner").get("impl").get("items").arr() {
                let Some(raw_mid) = x.i() else { continue };
                let mid = gid(cidx, raw_mid);
                let Some(m) = self.item(mid) else { continue };
                if m.get("inner").tag().0 == "function" {
                    methods.push((m.get("name").s().to_string(), mid));
                }
            }
            let provided: Vec<String> = im.get("inner").get("impl").get("provided_trait_methods").arr().iter().map(|x| x.s().to_string()).collect();
            for x in tr.get("inner").get("trait").get("items").arr() {
                let Some(raw_mid) = x.i() else { continue };
                let mid = gid(tcidx, raw_mid);
                let Some(m) = self.item(mid) else { continue };
                let n = m.get("name").s().to_string();
                if m.get("inner").tag().0 == "function" && provided.contains(&n) && !methods.iter().any(|(mn, _)| *mn == n) {
                    methods.push((n, mid));
                }
            }
            methods.sort();
            for (name, mid) in methods {
                if names_inherent.contains(&zid(&name)) {
                    continue;
                }
                let call = format!("<{} as {}>::{}", rt, tpath, name);
                self.cur_map = self.impl_maps.get(&iid).cloned().unwrap_or_default();
                self.emit_fn(Some((ti, Some(tpath.clone()))), mid, &zid(&name), &[], &call, &mut used);
                self.cur_map.clear();
            }
        }
        for (mid, name) in assoc {
            let cidx = cid_of(mid);
            let Some(m) = self.item(mid) else { continue };
            let ty = self.norm(&parse_ty(m.get("inner").get("assoc_const").get("type"), cidx), 0);
            let ty = subst(&ty, &HashMap::from([("Self".to_string(), Ty::Path(Box::new(PathTy { id: tid, name: String::new(), args: self.types[ti].type_args.clone(), binds: vec![], paren: None })))]));
            match self.ret(&ty, 0) {
                Ok(c) => {
                    let body = format!("let r = {}::{};\n    {}", rpath, name, c.apply("r"));
                    self.emit_special(ti, &zid(&name), &c.z, &c.ffi, &[], "", &body, false, &mut used);
                }
                Err(e) => self.skip(&self.tmod(ti), &format!("{}::{}", self.types[ti].rname, name), &e),
            }
        }
        if data_enum {
            self.emit_data_enum(ti, &mut used);
        } else {
            self.emit_fields(ti, &mut used);
        }
        let _ = copy;
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_dyn_type(&mut self, ti: usize, wrap: DynWrap, trait_id: i64, trait_args: &[Ty], trait_path: &str, rt: &str, zt: &str, used: &mut HashSet<String>) {
        self.units.push(Unit { module: vec![], desc: format!("dyn {}", trait_path), rust: String::new(), z: format!("struct {} {{ void *ptr; bool owned; }};\n", zt) });
        self.emit_special(ti, "free", "void", "", &[], "h: ZHandle", &format!("zdrop::<{}>(h)", rt), true, used);
        if let Some(u) = self.units.last_mut() {
            u.z = u.z.replace("{ c::", "{ if (!self->owned) return; c::").replace("(*self); }", "(*self); self->ptr = null; self->owned = false; }");
        }
        if wrap == DynWrap::Arc {
            self.emit_special(ti, "clone", &format!("@{}", zt), "ZHandle", &[], "h: ZHandle", &format!("zbox(::std::clone::Clone::clone(zref::<{}>(h)))", rt), true, used);
        }
        // Standard convenience constructors when the trait has File / Cursor impls.
        if wrap == DynWrap::Box {
            if let Some(tr_item) = self.item(trait_id) {
                let tcidx = cid_of(trait_id);
                let mut has_file = false;
                let mut has_cursor = false;
                for iid_j in tr_item.get("inner").get("trait").get("implementations").arr() {
                    let Some(raw_iid) = iid_j.i() else { continue };
                    let Some(im_item) = self.item(gid(tcidx, raw_iid)) else { continue };
                    let for_ty = parse_ty(im_item.get("inner").get("impl").get("for"), tcidx);
                    if let Ty::Path(p) = for_ty {
                        if let Some((_, pe)) = self.path_entry(p.id) {
                            let segs: Vec<&str> = pe.get("path").arr().iter().map(|s| s.s()).collect();
                            if segs == ["std", "fs", "File"] {
                                has_file = true;
                            } else if segs == ["std", "io", "cursor", "Cursor"] || segs == ["std", "io", "Cursor"] || p.name == "Cursor" {
                                has_cursor = true;
                            }
                        }
                    }
                }
                if has_file {
                    let body = format!(
                        "match ::std::fs::File::open(zs(a0)) {{ Ok(f) => ZResult::ok(zbox::<{}>(::std::boxed::Box::new(f))), Err(e) => ZResult::err(zerrmsg!(&e)) }}",
                        rt
                    );
                    self.emit_special(ti, "from_file", &format!("result<@{}>", zt), "ZResult<ZHandle>", &[("str", "path")], "a0: ZStr", &body, false, used);
                }
                if has_cursor {
                    let body = format!(
                        "zbox::<{}>(::std::boxed::Box::new(::std::io::Cursor::new(zsl(a0).to_vec())))",
                        rt
                    );
                    self.emit_special(ti, "from_bytes", &format!("@{}", zt), "ZHandle", &[("const uint8_t[:]", "data")], "a0: ZSlice<u8>", &body, false, used);
                }
            }
        }
        // Emit methods from the trait and its supertraits.
        let mut queue: std::collections::VecDeque<(i64, Vec<Ty>)> = Default::default();
        let mut seen: HashSet<i64> = HashSet::new();
        queue.push_back((trait_id, trait_args.to_vec()));
        while let Some((tid, targs)) = queue.pop_front() {
            let tid = self.canon(tid);
            if !seen.insert(tid) {
                continue;
            }
            let tcidx = cid_of(tid);
            let Some(tr_item) = self.item(tid) else { continue };
            let Some(tp) = self.traits.get(&tid).cloned() else { continue };
            let tr = tr_item.get("inner").get("trait");
            let mut tmap = HashMap::new();
            let mut gidx = 0usize;
            for gp in tr.get("generics").get("params").arr() {
                if gp.get("kind").tag().0 == "type" {
                    if let Some(a) = targs.get(gidx) {
                        tmap.insert(gp.get("name").s().to_string(), a.clone());
                    }
                    gidx += 1;
                }
            }
            let items: Vec<i64> = tr.get("items").arr().iter().filter_map(|x| x.i().map(|r| gid(tcidx, r))).collect();
            for mid in items {
                let Some(m) = self.item(mid) else { continue };
                if m.get("inner").tag().0 != "function" {
                    continue;
                }
                let name = m.get("name").s().to_string();
                let call = if targs.is_empty() {
                    format!("{}::{}", tp, name)
                } else {
                    let sargs = targs.iter().map(|a| self.rty(a)).collect::<Option<Vec<_>>>();
                    match sargs {
                        Some(v) => format!("<dyn {}<{}> as {}<{}>>::{}", tp, v.join(", "), tp, v.join(", "), name),
                        None => continue,
                    }
                };
                self.cur_map = tmap.clone();
                self.emit_fn(Some((ti, Some(tp.clone()))), mid, &zid(&name), &[], &call, used);
                self.cur_map.clear();
            }
            for b in parse_bounds(tr.get("bounds"), tcidx) {
                if !self.is_std_id(b.id) {
                    let bargs = b.args.iter().map(|a| self.norm(&subst(a, &tmap), 0)).collect();
                    queue.push_back((b.id, bargs));
                }
            }
        }
    }

    fn option_id(&self) -> i64 {
        for cidx in 0..self.crates.len() {
            for (k, p) in self.crates[cidx].paths.iter() {
                let segs: Vec<&str> = p.get("path").arr().iter().map(|x| x.s()).collect();
                if segs == ["core", "option", "Option"] {
                    return gid(cidx, k.parse().unwrap_or(-1));
                }
            }
        }
        -1
    }

    fn field_ty(&self, fid: i64, tmap: &HashMap<String, Ty>) -> Option<(String, Ty, bool)> {
        let f = self.item(fid)?;
        let cidx = cid_of(fid);
        let t = self.norm(&subst(&parse_ty(f.get("inner").get("struct_field"), cidx), tmap), 0);
        Some((f.get("name").s().to_string(), t, f.get("visibility").s() == "public"))
    }

    // Getters for public fields of structs.
    fn emit_fields(&mut self, ti: usize, used: &mut HashSet<String>) {
        let tid = self.types[ti].id;
        let cidx = cid_of(tid);
        let tmap = self.types[ti].type_map.clone();
        let Some(it) = self.item(tid) else { return };
        let kind = it.get("inner").get("struct").get("kind");
        let (k, v) = kind.tag();
        let fields: Vec<i64> = match k {
            "plain" => v.get("fields").arr().iter().filter_map(|x| x.i().map(|r| gid(cidx, r))).collect(),
            "tuple" => v.arr().iter().filter_map(|x| x.i().map(|r| gid(cidx, r))).collect(),
            _ => vec![],
        };
        let rt = self.handle_rty(&self.types[ti], "'static");
        for (i, fid) in fields.iter().enumerate() {
            let Some((name, ty, public)) = self.field_ty(*fid, &tmap) else { continue };
            if !public {
                continue;
            }
            let (zn, access) = if k == "tuple" { (format!("_{}", i), i.to_string()) } else { (zid(&name), name.clone()) };
            if used.iter().any(|u| u.split('(').next() == Some(zn.as_str())) {
                continue;
            }
            match self.ret(&Ty::Ref(false, Box::new(ty)), 0) {
                Ok(c) => {
                    let body = format!("let r = &zref::<{}>(h).{};\n    {}", rt, access, c.apply("r"));
                    self.emit_special(ti, &zn, &c.z, &c.ffi, &[], "h: ZHandle", &body, true, used);
                }
                Err(e) => self.skip(&self.tmod(ti), &format!("{}.{}", self.types[ti].rname, name), &e),
            }
        }
    }

    // Data enums: `kind()` plus `as_<variant>()` accessors that borrow fields.
    fn emit_data_enum(&mut self, ti: usize, used: &mut HashSet<String>) {
        let tid = self.types[ti].id;
        let cidx = cid_of(tid);
        let tmap = self.types[ti].type_map.clone();
        let Some(it) = self.item(tid) else { return };
        let zt = self.types[ti].zname.clone();
        let rt = self.handle_rty(&self.types[ti], "'static");
        let rpath = self.types[ti].rpath.clone();
        let mut kname = format!("{}Kind", zt);
        if self.types.iter().any(|t| t.zname == kname) {
            kname = format!("{}Variant", zt);
        }
        let mut variants = vec![];
        for vid in it.get("inner").get("enum").get("variants").arr() {
            let Some(raw_vid) = vid.i() else { continue };
            let Some(v) = self.item(gid(cidx, raw_vid)) else { continue };
            let (k, body) = v.get("inner").get("variant").get("kind").tag();
            let fields: Vec<i64> = match k {
                "tuple" => body.arr().iter().filter_map(|x| x.i().map(|r| gid(cidx, r))).collect(),
                "struct" => body.get("fields").arr().iter().filter_map(|x| x.i().map(|r| gid(cidx, r))).collect(),
                _ => vec![],
            };
            variants.push((v.get("name").s().to_string(), k.to_string(), fields));
        }
        let stripped = it.get("inner").get("enum").get("has_stripped_variants").b();
        // kind()
        let mut arms = String::new();
        for (i, (n, k, _)) in variants.iter().enumerate() {
            let pat = match k.as_str() {
                "tuple" => "(..)",
                "struct" => "{ .. }",
                _ => "",
            };
            let _ = write!(arms, "{}::{}{} => {}, ", rpath, n, pat, i);
        }
        let other = if stripped { variants.len() } else { 0 };
        let mut names: Vec<String> = variants.iter().map(|(n, _, _)| zid(n)).collect();
        if stripped {
            names.push("Other_".into());
        }
        self.units.push(Unit { module: vec![], desc: format!("enum {}", kname), rust: String::new(), z: format!("enum {} {{ {} }};\n", kname, names.join(", ")) });
        let body = format!("match zref::<{}>(h) {{ {}_ => {} }}", rt, arms, other);
        let kt = kname.clone();
        self.emit_special(ti, "kind", &kt, "::std::ffi::c_int", &[], "h: ZHandle", &body, true, used);
        for (n, k, fields) in variants {
            if fields.is_empty() {
                continue;
            }
            let mut parts = vec![];
            let mut binds = vec![];
            let mut ok = true;
            for (i, fid) in fields.iter().enumerate() {
                let Some((fname, ty, _)) = self.field_ty(*fid, &tmap) else { ok = false; break };
                match self.ret(&Ty::Ref(false, Box::new(ty)), 1) {
                    Ok(c) => parts.push(c),
                    Err(e) => {
                        self.skip(&self.tmod(ti), &format!("{}::{}", self.types[ti].rname, n), &e);
                        ok = false;
                        break;
                    }
                }
                binds.push(if k == "struct" { fname } else { format!("f{}", i) });
            }
            if !ok {
                continue;
            }
            let pat = if k == "struct" { format!("{{ {}, .. }}", binds.join(", ")) } else { format!("({})", binds.join(", ")) };
            let vals = binds.clone();
            let (z, ffi, val) = if parts.len() == 1 {
                (parts[0].z.clone(), parts[0].ffi.clone(), parts[0].apply(&vals[0]))
            } else {
                let tc = match self.tuple_ret(&parts, "t", false) {
                    Ok(c) => c,
                    Err(e) => {
                        self.skip(&self.tmod(ti), &format!("{}::{}", self.types[ti].rname, n), &e);
                        continue;
                    }
                };
                (tc.z.clone(), tc.ffi.clone(), tc.apply(&format!("({},)", vals.join(", "))))
            };
            let body = format!(
                "match zref::<{}>(h) {{ {}::{}{} => ZOption::some({}), _ => ZOption::none() }}",
                rt, rpath, n, pat, val
            );
            let mname = format!("as_{}", snake(&n));
            self.emit_special(ti, &zid(&mname), &format!("option<{}>", z), &format!("ZOption<{}>", ffi), &[], "h: ZHandle", &body, true, used);
        }
    }

    fn emit_free(&mut self) {
        let fns = self.fns.clone();
        let mut used: HashMap<Vec<String>, HashSet<String>> = HashMap::new();
        for (path, name, id) in fns {
            let mut call = format!("::{}", self.lib);
            for s in &path {
                call.push_str("::");
                call.push_str(s);
            }
            call.push_str("::");
            call.push_str(&name);
            let mut u = used.remove(&path).unwrap_or_default();
            self.emit_fn(None, id, &zid(&name), &path, &call, &mut u);
            used.insert(path, u);
        }
        let consts = self.consts.clone();
        for (path, name, id) in consts {
            let cidx = cid_of(id);
            let Some(it) = self.item(id) else { continue };
            let (k, v) = it.get("inner").tag();
            if k == "static" && v.get("is_mutable").b() {
                self.skip(&path, &name, "mutable static");
                continue;
            }
            let ty = self.norm(&parse_ty(v.get("type"), cidx), 0);
            let mut rpath = format!("::{}", self.lib);
            for s in &path {
                rpath.push_str("::");
                rpath.push_str(s);
            }
            rpath.push_str("::");
            rpath.push_str(&name);
            let zn = zid(&name);
            let sym = self.sym(&format!("{}_{}", path.join("_"), name));
            let mut rust = String::new();
            let local = self.local_type(&ty).map(|t| (matches!(t.kind, Kind::Handle | Kind::DynHandle { .. }), t.sync, self.handle_rty(t, "'static"), t.zname.clone()));
            let (zret, ffi, body) = match local {
                Some((true, sync, rt, zt)) if k == "static" || sync => {
                    let holder = if k == "static" {
                        rpath.clone()
                    } else {
                        let st = format!("{}_VALUE", sym.to_uppercase());
                        let _ = writeln!(rust, "static {}: {} = {};", st, rt, rpath);
                        st
                    };
                    (format!("@{}", zt), "ZHandle".to_string(), format!("zborrow(&{})", holder))
                }
                _ => match self.ret(&ty, 0) {
                    Ok(c) => (c.z.clone(), c.ffi.clone(), c.apply(&rpath)),
                    Err(e) => {
                        self.skip(&path, &name, &e);
                        continue;
                    }
                },
            };
            let _ = writeln!(rust, "#[no_mangle]\npub extern \"C\" fn {}() -> {} {{\n    {}\n}}", sym, ffi, body);
            let z = format!("{} c::{}();\n{} {}() {{ return c::{}(); }}\n", zret, sym, zret, zn, sym);
            self.units.push(Unit { module: path.clone(), desc: name.clone(), rust, z });
        }
    }

    // ------------------------------------------------ output

    fn render(&self, dropped: &HashMap<usize, String>) -> (String, Vec<(usize, usize, usize)>, BTreeMap<Vec<String>, String>) {
        let mut rs = String::from(PRELUDE);
        let mut ranges = vec![];
        for (i, u) in self.units.iter().enumerate() {
            if dropped.contains_key(&i) || u.rust.is_empty() {
                continue;
            }
            let start = rs.lines().count() + 1;
            rs.push_str(&u.rust);
            let end = rs.lines().count();
            ranges.push((i, start, end));
        }
        let mut files: BTreeMap<Vec<String>, String> = BTreeMap::new();
        let mut bodies: BTreeMap<Vec<String>, String> = BTreeMap::new();
        let mut skipped: BTreeMap<Vec<String>, Vec<String>> = BTreeMap::new();
        for (p, m) in &self.mods {
            skipped.entry(p.clone()).or_default().extend(m.skipped.iter().cloned());
        }
        for (i, u) in self.units.iter().enumerate() {
            if let Some(why) = dropped.get(&i) {
                skipped.entry(u.module.clone()).or_default().push(format!("{}: {}", u.desc, why));
                continue;
            }
            bodies.entry(u.module.clone()).or_default().push_str(&u.z);
        }
        let mut all: Vec<Vec<String>> = self.mods.keys().cloned().collect();
        all.extend(bodies.keys().cloned());
        all.push(vec![]);
        all.sort();
        all.dedup();
        for p in all {
            let root = p.is_empty();
            let typedefs = self.mods.get(&p).map(|m| m.typedefs.clone()).unwrap_or_default();
            let body = bodies.get(&p).cloned().unwrap_or_default();
            if !root && typedefs.is_empty() && body.is_empty() && skipped.get(&p).map_or(true, |s| s.is_empty()) {
                continue;
            }
            let mut z = String::new();
            let _ = writeln!(z, "// Generated by zc from the rustdoc of `{}`. Do not edit.", self.lib);
            let mut ns = format!("rust::{}", self.alias);
            for s in &p {
                ns.push_str("::");
                ns.push_str(&zid(s));
            }
            let _ = writeln!(z, "ns {};\nimport z::string;\nimport z::vec;", ns);
            let prefix = if root { "" } else { "r__::" };
            if !root {
                let _ = writeln!(z, "import rust::{} as r__;", self.alias);
            }
            z.push('\n');
            for td in &typedefs {
                let _ = writeln!(z, "{}", td.replace('@', prefix));
            }
            if !typedefs.is_empty() {
                z.push('\n');
            }
            if root {
                // Type declarations come first so later signatures can use them.
                let (decls, rest): (Vec<&str>, Vec<&str>) =
                    body.split_inclusive('\n').partition(|l| l.starts_with("struct ") || l.starts_with("enum "));
                for l in decls {
                    z.push_str(l);
                }
                z.push('\n');
                for l in rest {
                    z.push_str(&l.replace('@', prefix));
                }
            } else {
                z.push_str(&body.replace('@', prefix));
            }
            if let Some(s) = skipped.get(&p) {
                if !s.is_empty() {
                    z.push_str("\n// Not bridged:\n");
                    for line in s {
                        let _ = writeln!(z, "//   {}", line.replace('\n', " "));
                    }
                }
            }
            files.insert(p, z);
        }
        (rs, ranges, files)
    }
}

fn generic_bounds(g: &J, cidx: usize) -> HashMap<String, Vec<PathTy>> {
    let mut m: HashMap<String, Vec<PathTy>> = HashMap::new();
    for p in g.get("params").arr() {
        let (k, v) = p.get("kind").tag();
        if k == "type" {
            m.entry(p.get("name").s().to_string()).or_default().extend(parse_bounds(v.get("bounds"), cidx));
        }
    }
    for w in g.get("where_predicates").arr() {
        let (k, v) = w.tag();
        if k == "bound_predicate" {
            if let Ty::Gen(n) = parse_ty(v.get("type"), cidx) {
                m.entry(n).or_default().extend(parse_bounds(v.get("bounds"), cidx));
            }
        }
    }
    m
}

const PRELUDE: &str = r#"// Generated by zc. Do not edit.
#![allow(unused, dead_code, non_snake_case, non_camel_case_types, unreachable_patterns, deprecated)]
#![allow(improper_ctypes_definitions, clippy::all)]
use ::std::ffi::{c_char, c_int, c_void};
use ::std::mem::MaybeUninit;

extern "C" {
    fn malloc(n: usize) -> *mut c_void;
    fn free(p: *mut c_void);
    fn abort() -> !;
}

#[repr(C)] #[derive(Clone, Copy)] pub struct ZStr { ptr: *const u8, len: usize }
#[repr(C)] pub struct ZString { data: *mut u8, len: usize, cap: usize }
#[repr(C)] #[derive(Clone, Copy)] pub struct ZSlice<T> { ptr: *const T, len: usize }
#[repr(C)] #[derive(Clone, Copy)] pub struct ZSliceMut<T> { ptr: *mut T, len: usize }
#[repr(C)] pub struct ZVec<T> { data: *mut T, len: usize, cap: usize }
#[repr(C)] pub struct ZOption<T> { has: c_int, val: MaybeUninit<T> }
#[repr(C)] pub struct ZResult<T> { error: c_int, errmsg: *const c_char, val: MaybeUninit<T> }
#[repr(C)] pub struct ZResultUnit { error: c_int, errmsg: *const c_char }
#[repr(C)] #[derive(Clone, Copy)] pub struct ZHandle { ptr: *mut c_void, owned: bool }
#[repr(C)] pub struct ZTup2<A, B> { a: A, b: B }
#[repr(C)] pub struct ZTup3<A, B, C> { a: A, b: B, c: C }
#[repr(C)] pub struct ZTup4<A, B, C, D> { a: A, b: B, c: C, d: D }
#[repr(C)] #[derive(Clone, Copy)] pub struct ZFn<F> { code: F, env: *mut c_void }

impl<T> ZOption<T> {
    fn some(v: T) -> Self { ZOption { has: 1, val: MaybeUninit::new(v) } }
    fn none() -> Self { ZOption { has: 0, val: MaybeUninit::uninit() } }
}
impl<T> ZResult<T> {
    fn ok(v: T) -> Self { ZResult { error: 0, errmsg: ::std::ptr::null(), val: MaybeUninit::new(v) } }
    fn err(m: *const c_char) -> Self { ZResult { error: 1, errmsg: m, val: MaybeUninit::uninit() } }
}

fn zalloc(n: usize) -> *mut u8 {
    let p = unsafe { malloc(if n == 0 { 1 } else { n }) } as *mut u8;
    if p.is_null() { unsafe { abort() } }
    p
}
fn zs(s: ZStr) -> &'static str {
    if s.len == 0 { return ""; }
    let b = unsafe { ::std::slice::from_raw_parts(s.ptr, s.len) };
    match ::std::str::from_utf8(b) {
        Ok(t) => t,
        Err(_) => unsafe { abort() },
    }
}
fn zstr_of(s: &str) -> ZStr { ZStr { ptr: s.as_ptr(), len: s.len() } }
fn zstring(s: &str) -> ZString {
    let p = zalloc(s.len() + 1);
    unsafe {
        ::std::ptr::copy_nonoverlapping(s.as_ptr(), p, s.len());
        *p.add(s.len()) = 0;
    }
    ZString { data: p, len: s.len(), cap: s.len() + 1 }
}
fn zstring_take(s: ZString) -> String {
    if s.data.is_null() { return String::new(); }
    let b = unsafe { ::std::slice::from_raw_parts(s.data, s.len) };
    let out = String::from_utf8_lossy(b).into_owned();
    unsafe { free(s.data as *mut c_void) };
    out
}
fn zsl<T>(s: ZSlice<T>) -> &'static [T] {
    if s.len == 0 || s.ptr.is_null() { return &[]; }
    unsafe { ::std::slice::from_raw_parts(s.ptr, s.len) }
}
fn zslm<T>(s: ZSliceMut<T>) -> &'static mut [T] {
    if s.len == 0 || s.ptr.is_null() { return &mut []; }
    unsafe { ::std::slice::from_raw_parts_mut(s.ptr, s.len) }
}
fn zslice_of<T>(s: &[T]) -> ZSlice<T> { ZSlice { ptr: s.as_ptr(), len: s.len() } }
// Views a slice of (nested) primitive arrays, such as `&[[f32; 3]]`, as its flat elements.
fn zflat<A, T>(s: &[A]) -> &[T] {
    let n = s.len() * (::std::mem::size_of::<A>() / ::std::mem::size_of::<T>());
    unsafe { ::std::slice::from_raw_parts(s.as_ptr() as *const T, n) }
}
// A `[T; N]` from a Z slice: extra elements are ignored and missing ones are zero.
fn zarr<T: Copy + Default, const N: usize>(s: &[T]) -> [T; N] {
    let mut a = [T::default(); N];
    let n = s.len().min(N);
    a[..n].copy_from_slice(&s[..n]);
    a
}
fn zvec<T>(v: Vec<T>) -> ZVec<T> {
    let n = v.len();
    let p = zalloc(n * ::std::mem::size_of::<T>()) as *mut T;
    let mut i = 0;
    for x in v {
        unsafe { p.add(i).write(x) };
        i += 1;
    }
    ZVec { data: p, len: n, cap: n }
}
fn zopt<T>(o: ZOption<T>) -> Option<T> {
    if o.has != 0 { Some(unsafe { o.val.assume_init() }) } else { None }
}
fn zbox<T>(v: T) -> ZHandle { ZHandle { ptr: Box::into_raw(Box::new(v)) as *mut c_void, owned: true } }
fn zborrow<T>(v: &T) -> ZHandle { ZHandle { ptr: v as *const T as *mut c_void, owned: false } }
fn zref<'a, T>(h: ZHandle) -> &'a T {
    if h.ptr.is_null() { unsafe { abort() } }
    unsafe { &*(h.ptr as *const T) }
}
fn zmut<'a, T>(h: ZHandle) -> &'a mut T {
    if h.ptr.is_null() { unsafe { abort() } }
    unsafe { &mut *(h.ptr as *mut T) }
}
// Moves the value out of an owned handle and clears it.
fn ztake<T>(h: *mut ZHandle) -> T {
    let hh = unsafe { &mut *h };
    if hh.ptr.is_null() || !hh.owned { unsafe { abort() } }
    let b = unsafe { Box::from_raw(hh.ptr as *mut T) };
    hh.ptr = ::std::ptr::null_mut();
    hh.owned = false;
    *b
}
// Like ztake, but clones values behind borrowed handles.
fn ztake_clone<T: Clone>(h: *mut ZHandle) -> T {
    let hh = unsafe { &mut *h };
    if hh.ptr.is_null() { unsafe { abort() } }
    if !hh.owned { return unsafe { &*(hh.ptr as *const T) }.clone(); }
    ztake(h)
}
fn zdrop<T>(h: ZHandle) {
    if h.owned && !h.ptr.is_null() { drop(unsafe { Box::from_raw(h.ptr as *mut T) }); }
}

// `&mut String` / `&mut Vec<T>` arguments: copied in, written back on drop.
struct ZStringMut { p: *mut ZString, s: String }
impl ZStringMut {
    fn new(p: *mut ZString) -> Self {
        let z = unsafe { &*p };
        let s = if z.data.is_null() { String::new() } else {
            String::from_utf8_lossy(unsafe { ::std::slice::from_raw_parts(z.data, z.len) }).into_owned()
        };
        ZStringMut { p, s }
    }
}
impl Drop for ZStringMut {
    fn drop(&mut self) {
        let z = unsafe { &mut *self.p };
        if !z.data.is_null() { unsafe { free(z.data as *mut c_void) }; }
        *z = zstring(&self.s);
    }
}
struct ZVecMut<T: Copy> { p: *mut ZVec<T>, v: Vec<T> }
impl<T: Copy> ZVecMut<T> {
    fn new(p: *mut ZVec<T>) -> Self {
        let z = unsafe { &*p };
        let v = if z.data.is_null() { Vec::new() } else { unsafe { ::std::slice::from_raw_parts(z.data, z.len) }.to_vec() };
        ZVecMut { p, v }
    }
}
impl<T: Copy> Drop for ZVecMut<T> {
    fn drop(&mut self) {
        let z = unsafe { &mut *self.p };
        if !z.data.is_null() { unsafe { free(z.data as *mut c_void) }; }
        *z = zvec(::std::mem::take(&mut self.v));
    }
}

// Error text: Display if the error has it, else Debug, else a fixed message.
struct ZErr<'a, T>(&'a T);
trait ZErrDisplay { fn zmsg(&self) -> String; }
trait ZErrDebug { fn zmsg(&self) -> String; }
trait ZErrAny { fn zmsg(&self) -> String; }
impl<T: ::std::fmt::Display> ZErrDisplay for &&ZErr<'_, T> { fn zmsg(&self) -> String { self.0.to_string() } }
impl<T: ::std::fmt::Debug> ZErrDebug for &ZErr<'_, T> { fn zmsg(&self) -> String { format!("{:?}", self.0) } }
impl<T> ZErrAny for ZErr<'_, T> { fn zmsg(&self) -> String { "error".into() } }
fn zcstr(s: &str) -> *const c_char {
    let p = zalloc(s.len() + 1);
    unsafe {
        ::std::ptr::copy_nonoverlapping(s.as_ptr(), p, s.len());
        *p.add(s.len()) = 0;
    }
    p as *const c_char
}
macro_rules! zerrmsg { ($e:expr) => { zcstr(&(&&&ZErr($e)).zmsg()) }; }

"#;

// ---------------------------------------------------------------- driver

fn write_changed(path: &str, text: &str) -> std::io::Result<()> {
    if std::fs::read_to_string(path).ok().as_deref() == Some(text) {
        return Ok(());
    }
    std::fs::write(path, text)
}

fn z_file_name(p: &[String]) -> String {
    if p.is_empty() {
        "lib.z".into()
    } else {
        format!("{}.z", p.iter().map(|s| zid(s)).collect::<Vec<_>>().join("."))
    }
}

// Lines of lib.rs that rustc reports errors for.
fn check(bridge: &str, target_dir: &str) -> Result<Vec<(usize, String)>, String> {
    let manifest = format!("{}/Cargo.toml", bridge);
    let out = Command::new("cargo")
        .args(["check", "--lib", "--message-format=json", "--manifest-path", &manifest, "--target-dir", target_dir])
        .output()
        .map_err(|e| format!("cannot run cargo check: {}", e))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let lib = format!("{}/lib.rs", bridge);
    let mut errs = vec![];
    let mut other = String::new();
    for line in text.lines() {
        let Ok(j) = (Parser { s: line.as_bytes(), i: 0 }).value() else { continue };
        if j.get("reason").s() != "compiler-message" {
            continue;
        }
        let msg = j.get("message");
        if msg.get("level").s() != "error" {
            continue;
        }
        let mut found = false;
        for sp in msg.get("spans").arr() {
            let f = sp.get("file_name").s();
            if f == "lib.rs" || f.ends_with("/lib.rs") && (f == lib || f.ends_with(&format!("{}/lib.rs", bridge.rsplit('/').next().unwrap_or("")))) {
                if let Some(l) = sp.get("line_start").i() {
                    errs.push((l as usize, msg.get("message").s().to_string()));
                    found = true;
                }
            }
        }
        if !found && !msg.get("message").s().starts_with("aborting") && !msg.get("message").s().starts_with("could not compile") {
            other.push_str(msg.get("rendered").s());
        }
    }
    if !out.status.success() && errs.is_empty() {
        let mut e = other;
        if e.is_empty() {
            e = String::from_utf8_lossy(&out.stderr).into_owned();
        }
        return Err(format!("the Rust bridge does not build:\n{}", e));
    }
    Ok(errs)
}

// Discovers direct `pub use ext_crate [as alias];` re-exports of non-std crates.
fn find_reexported_crates(doc: &J) -> Vec<(Vec<String>, String)> {
    let J::Obj(index) = doc.get("index") else { return vec![] };
    let J::Obj(paths) = doc.get("paths") else { return vec![] };
    let mut ext = HashMap::new();
    if let J::Obj(m) = doc.get("external_crates") {
        for (k, v) in m {
            ext.insert(k.parse::<i64>().unwrap_or(-1), v.get("name").s().to_string());
        }
    }
    let root = doc.get("root").i().unwrap_or(0);
    let mut queue: std::collections::VecDeque<(i64, Vec<String>)> = Default::default();
    let mut seen_mod: HashSet<i64> = HashSet::new();
    let mut found: Vec<(Vec<String>, String)> = vec![];
    let mut seen_crate: HashSet<String> = HashSet::new();
    queue.push_back((root, vec![]));
    while let Some((mid, prefix)) = queue.pop_front() {
        if !seen_mod.insert(mid) || prefix.len() > 6 {
            continue;
        }
        let Some(m) = index.get(&mid.to_string()) else { continue };
        for child in m.get("inner").get("module").get("items").arr() {
            let Some(cid) = child.i() else { continue };
            let Some(it) = index.get(&cid.to_string()) else { continue };
            if it.get("visibility").s() != "public" || it.get("crate_id").i() != Some(0) {
                continue;
            }
            let (k, v) = it.get("inner").tag();
            match k {
                "module" => {
                    let mut p = prefix.clone();
                    p.push(it.get("name").s().to_string());
                    queue.push_back((cid, p));
                }
                "use" if !v.get("is_glob").b() => {
                    let Some(tid) = v.get("id").i() else { continue };
                    if index.get(&tid.to_string()).map_or(false, |t| t.get("crate_id").i() == Some(0)) {
                        continue;
                    }
                    let Some(pe) = paths.get(&tid.to_string()) else { continue };
                    if pe.get("kind").s() != "module" || pe.get("path").arr().len() != 1 {
                        continue;
                    }
                    let krate = pe.get("crate_id").i().unwrap_or(-1);
                    let Some(cname) = ext.get(&krate) else { continue };
                    if matches!(cname.as_str(), "std" | "core" | "alloc" | "proc_macro" | "test") {
                        continue;
                    }
                    if seen_crate.insert(cname.clone()) {
                        let mut p = prefix.clone();
                        p.push(v.get("name").s().to_string());
                        found.push((p, cname.clone()));
                    }
                }
                _ => {}
            }
        }
    }
    found
}

fn load_ext_doc(bridge: &str, doc_dir: &str, crate_name: &str) -> Option<J> {
    let json_path = format!("{}/doc/{}.json", doc_dir, crate_name);
    if !std::path::Path::new(&json_path).is_file() {
        let manifest = format!("{}/Cargo.toml", bridge);
        let hyphen = crate_name.replace('_', "-");
        let mut pkgs = vec![crate_name.to_string()];
        if hyphen != crate_name {
            pkgs.push(hyphen);
        }
        let mut ok = false;
        for pkg in pkgs {
            let out = Command::new("cargo")
                .env("RUSTC_BOOTSTRAP", "1")
                .args(["rustdoc", "--lib", "--quiet", "--manifest-path", &manifest, "-p", &pkg, "--target-dir", doc_dir, "--", "-Z", "unstable-options", "--output-format", "json"])
                .output();
            if out.map_or(false, |o| o.status.success()) && std::path::Path::new(&json_path).is_file() {
                ok = true;
                break;
            }
        }
        if !ok {
            return None;
        }
    }
    let text = std::fs::read(&json_path).ok()?;
    (Parser { s: &text, i: 0 }).value().ok()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 8 {
        eprintln!("usage: zc-rust-bridge <rustdoc.json> <alias> <lib> <bridge dir> <z src dir> <target dir> <generics file>");
        std::process::exit(2);
    }
    let text = std::fs::read(&args[1]).unwrap_or_else(|e| {
        eprintln!("cannot read {}: {}", args[1], e);
        std::process::exit(1)
    });
    let root_doc = (Parser { s: &text, i: 0 }).value().unwrap_or_else(|e| {
        eprintln!("cannot parse {}: {}", args[1], e);
        std::process::exit(1)
    });
    if !matches!(root_doc.get("index"), J::Obj(_)) || !matches!(root_doc.get("paths"), J::Obj(_)) {
        eprintln!("{}: not rustdoc JSON", args[1]);
        std::process::exit(1);
    }
    let bridge = &args[4];
    // `<doc_dir>/doc/<lib>.json` -> `<doc_dir>`
    let doc_dir = std::path::Path::new(&args[1])
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut all_docs: Vec<(String, Vec<String>, J)> = vec![(args[3].clone(), vec![], root_doc)];
    if !doc_dir.is_empty() {
        for (mount, cname) in find_reexported_crates(&all_docs[0].2) {
            if let Some(d) = load_ext_doc(bridge, &doc_dir, &cname) {
                all_docs.push((cname, mount, d));
            }
        }
    }
    let mut crates: Vec<CrateDoc<'_>> = vec![];
    let mut ext_canon: HashMap<(String, Vec<String>), i64> = HashMap::new();
    for (cidx, (name, mount, doc)) in all_docs.iter().enumerate() {
        let J::Obj(index) = doc.get("index") else { continue };
        let J::Obj(paths) = doc.get("paths") else { continue };
        let mut ext = HashMap::new();
        if let J::Obj(m) = doc.get("external_crates") {
            for (k, v) in m {
                ext.insert(k.parse::<i64>().unwrap_or(-1), v.get("name").s().to_string());
            }
        }
        let root = gid(cidx, doc.get("root").i().unwrap_or(0));
        for (k, p) in paths.iter() {
            if p.get("crate_id").i() == Some(0) {
                if let Ok(raw) = k.parse::<i64>() {
                    let segs: Vec<String> = p.get("path").arr().iter().map(|s| s.s().to_string()).collect();
                    ext_canon.insert((name.clone(), segs), gid(cidx, raw));
                }
            }
        }
        crates.push(CrateDoc { name: name.clone(), mount: mount.clone(), index, paths, ext, root });
    }
    let mut g = Gen {
        crates,
        ext_canon,
        lib: args[3].clone(),
        alias: args[2].clone(),
        types: vec![],
        type_by_id: HashMap::new(),
        type_inst_map: HashMap::new(),
        dyn_map: HashMap::new(),
        dyn_queue: vec![],
        generic_types: vec![],
        traits: HashMap::new(),
        mods: BTreeMap::new(),
        fns: vec![],
        consts: vec![],
        units: vec![],
        syms: HashSet::new(),
        impl_maps: HashMap::new(),
        cur_map: HashMap::new(),
        inst: BTreeMap::new(),
        inst_used: HashSet::new(),
    };
    // `item = A, B | C, D`: one instantiation per `|`, one type per generic parameter.
    for line in std::fs::read_to_string(&args[7]).unwrap_or_default().lines() {
        if let Some((k, v)) = line.split_once('=') {
            let list = split_top(v, '|').into_iter().filter(|x| !x.is_empty()).collect();
            g.inst.insert(k.trim().to_string(), list);
        }
    }
    g.discover();
    g.scan_impls();
    for ti in 0..g.types.len() {
        g.emit_type(ti);
    }
    g.emit_free();
    // Emit any `Box<dyn Trait>` / `Arc<dyn Trait>` types discovered while emitting methods/functions.
    let mut dq_idx = 0usize;
    while dq_idx < g.dyn_queue.len() {
        let ti = g.dyn_queue[dq_idx];
        dq_idx += 1;
        g.emit_type(ti);
    }
    for k in g.inst.keys() {
        if !g.inst_used.contains(k) {
            eprintln!("warning: [rust.{}] `{}` is not a generic function, method, or type of `{}`", g.alias, k, g.lib);
        }
    }
    let lib_rs = format!("{}/lib.rs", bridge);
    let mut dropped: HashMap<usize, String> = HashMap::new();
    let mut rounds = 0;
    let files = loop {
        let (rs, ranges, files) = g.render(&dropped);
        if let Err(e) = write_changed(&lib_rs, &rs) {
            eprintln!("cannot write {}: {}", lib_rs, e);
            std::process::exit(1);
        }
        let errs = match check(bridge, &args[6]) {
            Ok(e) => e,
            Err(e) => {
                eprintln!("{}", e);
                std::process::exit(1);
            }
        };
        if errs.is_empty() {
            break files;
        }
        rounds += 1;
        let mut progress = false;
        for (line, msg) in errs {
            if let Some((u, _, _)) = ranges.iter().find(|(_, s, e)| line >= *s && line <= *e) {
                if !dropped.contains_key(u) {
                    dropped.insert(*u, format!("bridge does not compile ({})", msg));
                    progress = true;
                }
            }
        }
        if !progress || rounds > 8 {
            eprintln!("the Rust bridge for `{}` does not build; see {}", g.lib, lib_rs);
            std::process::exit(1);
        }
    };
    let zdir = &args[5];
    let _ = std::fs::create_dir_all(zdir);
    let mut keep = HashSet::new();
    for (p, z) in &files {
        let name = z_file_name(p);
        if let Err(e) = write_changed(&format!("{}/{}", zdir, name), z) {
            eprintln!("cannot write {}/{}: {}", zdir, name, e);
            std::process::exit(1);
        }
        keep.insert(name);
    }
    if let Ok(rd) = std::fs::read_dir(zdir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if !keep.contains(&n) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}
