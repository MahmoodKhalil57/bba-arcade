//! A small markup language for game text, HTML-flavoured so strings read naturally in game code:
//! `"<kbd>E</kbd>Buy rope<small>12 coins</small>"`.
//!
//! Inline: `<b>`, `<i>`, `<kbd>` (a key cap), `<span class="drip">` (animated rainbow), `<span style="color:#f60">`
//! (also `var(--gold)` style theme names), `<b style=...>`. Blocks (start a new line): `<br>`, `<div>`, `<h4>`
//! (a heading), `<small>` (a smaller second line), `<div class="sub">`. Entities: `&amp; &lt; &gt; &quot; &middot;
//! &times; &nbsp; &#123;`. Unknown tags are ignored, so text never breaks.
use bevy::prelude::*;

/// how a run of text looks
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub small: bool,
    pub kbd: bool,
    pub head: bool,
    pub drip: bool,
    pub sub: bool,
    pub color: Option<Color>,
}

/// a run of text with one style
#[derive(Clone, Debug, PartialEq)]
pub struct Span { pub text: String, pub style: Style }

/// a colour written in game text: `#rgb`, `#rrggbb`, `#rrggbbaa`, or a theme name (`gold`, `var(--bad)`...)
pub fn css_color(s: &str) -> Option<Color> {
    let s = s.trim();
    let name = s.strip_prefix("var(--").and_then(|x| x.strip_suffix(')')).unwrap_or(s);
    if let Some(c) = named(name) { return Some(c); }
    let h = s.strip_prefix('#')?;
    let v = |i: usize, n: usize| u8::from_str_radix(&h[i..i + n], 16).ok().map(|x| if n == 1 { x * 17 } else { x });
    match h.len() {
        3 => Some(Color::srgb_u8(v(0, 1)?, v(1, 1)?, v(2, 1)?)),
        6 => Some(Color::srgb_u8(v(0, 2)?, v(2, 2)?, v(4, 2)?)),
        8 => Some(Color::srgba_u8(v(0, 2)?, v(2, 2)?, v(4, 2)?, v(6, 2)?)),
        _ => None,
    }
}

fn named(n: &str) -> Option<Color> {
    let t = crate::Palette::default();
    Some(match n {
        "gold" => t.gold, "bad" | "red" => t.bad, "good" | "green" => t.good, "sub" => t.sub, "txt" | "white" => t.text,
        "wood" => t.wood, "ink" | "black" => t.ink,
        _ => return None,
    })
}

fn entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&', "lt" => '<', "gt" => '>', "quot" => '"', "apos" | "#39" => '\'', "nbsp" => '\u{a0}',
        "middot" => '·', "times" => '×', "rarr" => '→', "larr" => '←', "hellip" => '…', "mdash" => '—', "ndash" => '–',
        _ => {
            let n = name.strip_prefix('#')?;
            let code = if let Some(x) = n.strip_prefix('x') { u32::from_str_radix(x, 16).ok()? } else { n.parse().ok()? };
            char::from_u32(code)?
        }
    })
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let i = tag.find(&format!("{name}="))?;
    let rest = &tag[i + name.len() + 1..];
    let q = rest.chars().next()?;
    if q == '"' || q == '\'' { let rest = &rest[1..]; Some(&rest[..rest.find(q)?]) } else { Some(rest.split([' ', '/']).next().unwrap_or("")) }
}

/// markup -> styled runs (adjacent runs with the same style are merged; a trailing newline is dropped)
pub fn parse(src: &str) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let mut stack: Vec<(String, Style)> = Vec::new();
    let mut cur = Style::default();
    let push = |out: &mut Vec<Span>, text: &str, st: &Style| {
        if text.is_empty() { return; }
        if let Some(last) = out.last_mut() && last.style == *st { last.text.push_str(text); return; }
        out.push(Span { text: text.to_string(), style: st.clone() });
    };
    let ends_line = |out: &Vec<Span>| out.last().is_none_or(|s| s.text.ends_with('\n'));
    let mut rest = src;
    while !rest.is_empty() {
        let next = rest.find(['<', '&']).unwrap_or(rest.len());
        push(&mut out, &rest[..next], &cur);
        rest = &rest[next..];
        if rest.starts_with('&') {
            match rest.find(';').filter(|&e| e < 10).and_then(|e| entity(&rest[1..e]).map(|c| (c, e))) {
                Some((c, e)) => { push(&mut out, &c.to_string(), &cur); rest = &rest[e + 1..]; }
                None => { push(&mut out, "&", &cur); rest = &rest[1..]; }
            }
            continue;
        }
        if rest.starts_with('<') {
            let Some(end) = rest.find('>') else { push(&mut out, rest, &cur); break; };
            let tag = &rest[1..end];
            rest = &rest[end + 1..];
            let closing = tag.starts_with('/');
            let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
            let block = matches!(name.as_str(), "div" | "h4" | "h3" | "p" | "small");
            if name == "br" { push(&mut out, "\n", &cur); continue; }
            if closing {
                if let Some(i) = stack.iter().rposition(|(n, _)| *n == name) {
                    cur = stack[i].1.clone();
                    stack.truncate(i);
                    if block && !ends_line(&out) { push(&mut out, "\n", &cur); }
                }
                continue;
            }
            if block && !ends_line(&out) { push(&mut out, "\n", &cur); }
            let mut st = cur.clone();
            match name.as_str() {
                "b" | "strong" => st.bold = true,
                "i" | "em" => st.italic = true,
                "small" => st.small = true,
                "kbd" => st.kbd = true,
                "h4" | "h3" => st.head = true,
                _ => {}
            }
            if let Some(cls) = attr(tag, "class") {
                for c in cls.split_whitespace() { match c { "drip" => st.drip = true, "sub" => st.sub = true, "no" => st.sub = true, _ => {} } }
            }
            if let Some(css) = attr(tag, "style") {
                for decl in css.split(';') {
                    if let Some((k, v)) = decl.split_once(':') && k.trim() == "color" && let Some(c) = css_color(v) { st.color = Some(c); }
                }
            }
            if !tag.ends_with('/') { stack.push((name, cur.clone())); cur = st; }
            continue;
        }
    }
    if let Some(last) = out.last_mut() && last.text.ends_with('\n') { last.text.pop(); if last.text.is_empty() { out.pop(); } }
    out
}

/// markup -> plain text (for logs, accessibility, the window title)
pub fn plain(src: &str) -> String { parse(src).into_iter().map(|s| s.text).collect() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spans() {
        let s = parse("<kbd>E</kbd>Dig mud<small>3 left &middot; empty paws</small>");
        assert_eq!(s.len(), 3);
        assert!(s[0].style.kbd);
        assert_eq!(s[1].text, "Dig mud\n");
        assert_eq!(s[2].text, "3 left · empty paws");
        assert!(s[2].style.small);
        let s = parse("a <span style=\"color:#ff6a4d\">red</span> <b>bold</b><br>x");
        assert_eq!(s[1].style.color, css_color("#ff6a4d"));
        assert_eq!(plain("<h4>Quest</h4><div class=\"sub\">go</div>"), "Quest\ngo");
    }
}
