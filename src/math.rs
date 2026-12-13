/// Pure-Rust LaTeX math reference data and lightweight Unicode pretty-formatter
/// for rendering LaTeX equations cleanly in Preview mode without external engines.

#[derive(Clone, Copy, Debug)]
pub struct LatexRefItem {
    pub label: &'static str,
    pub preview: &'static str,
    pub snippet: &'static str,
    pub hint: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct LatexRefGroup {
    pub title: &'static str,
    pub items: &'static [LatexRefItem],
}

pub const LATEX_REFERENCE: &[LatexRefGroup] = &[
    LatexRefGroup {
        title: "Structures",
        items: &[
            LatexRefItem {
                label: "Fraction",
                preview: "a/b",
                snippet: r"\frac{a}{b}",
                hint: r"\frac{num}{den}",
            },
            LatexRefItem {
                label: "Root",
                preview: "√x",
                snippet: r"\sqrt{x}",
                hint: r"\sqrt{x}",
            },
            LatexRefItem {
                label: "Power",
                preview: "xⁿ",
                snippet: "x^{n}",
                hint: "x^{n}",
            },
            LatexRefItem {
                label: "Subscript",
                preview: "xᵢ",
                snippet: "x_{i}",
                hint: "x_{i}",
            },
            LatexRefItem {
                label: "Sum",
                preview: "∑",
                snippet: r"\sum_{i=1}^{n} x_i",
                hint: r"\sum_{i=1}^{n}",
            },
            LatexRefItem {
                label: "Integral",
                preview: "∫",
                snippet: r"\int_{a}^{b} f(x)\,dx",
                hint: r"\int_{a}^{b}",
            },
            LatexRefItem {
                label: "Limit",
                preview: "lim",
                snippet: r"\lim_{x \to \infty} f(x)",
                hint: r"\lim_{x \to \infty}",
            },
            LatexRefItem {
                label: "Matrix",
                preview: "[⋮]",
                snippet: "\\begin{pmatrix}\n  a & b \\\\\n  c & d\n\\end{pmatrix}",
                hint: "pmatrix 2×2",
            },
        ],
    },
    LatexRefGroup {
        title: "Greek & Symbols",
        items: &[
            LatexRefItem {
                label: "alpha",
                preview: "α",
                snippet: r"\alpha",
                hint: r"\alpha",
            },
            LatexRefItem {
                label: "beta",
                preview: "β",
                snippet: r"\beta",
                hint: r"\beta",
            },
            LatexRefItem {
                label: "gamma",
                preview: "γ",
                snippet: r"\gamma",
                hint: r"\gamma",
            },
            LatexRefItem {
                label: "delta",
                preview: "Δ",
                snippet: r"\Delta",
                hint: r"\Delta",
            },
            LatexRefItem {
                label: "theta",
                preview: "θ",
                snippet: r"\theta",
                hint: r"\theta",
            },
            LatexRefItem {
                label: "lambda",
                preview: "λ",
                snippet: r"\lambda",
                hint: r"\lambda",
            },
            LatexRefItem {
                label: "pi",
                preview: "π",
                snippet: r"\pi",
                hint: r"\pi",
            },
            LatexRefItem {
                label: "sigma",
                preview: "σ",
                snippet: r"\sigma",
                hint: r"\sigma",
            },
            LatexRefItem {
                label: "omega",
                preview: "ω",
                snippet: r"\omega",
                hint: r"\omega",
            },
            LatexRefItem {
                label: "infty",
                preview: "∞",
                snippet: r"\infty",
                hint: r"\infty",
            },
            LatexRefItem {
                label: "pm",
                preview: "±",
                snippet: r"\pm",
                hint: r"\pm",
            },
            LatexRefItem {
                label: "times",
                preview: "×",
                snippet: r"\times",
                hint: r"\times",
            },
            LatexRefItem {
                label: "cdot",
                preview: "·",
                snippet: r"\cdot",
                hint: r"\cdot",
            },
            LatexRefItem {
                label: "leq",
                preview: "≤",
                snippet: r"\leq",
                hint: r"\leq",
            },
            LatexRefItem {
                label: "geq",
                preview: "≥",
                snippet: r"\geq",
                hint: r"\geq",
            },
            LatexRefItem {
                label: "neq",
                preview: "≠",
                snippet: r"\neq",
                hint: r"\neq",
            },
            LatexRefItem {
                label: "approx",
                preview: "≈",
                snippet: r"\approx",
                hint: r"\approx",
            },
            LatexRefItem {
                label: "to",
                preview: "→",
                snippet: r"\to",
                hint: r"\to",
            },
            LatexRefItem {
                label: "in",
                preview: "∈",
                snippet: r"\in",
                hint: r"\in",
            },
            LatexRefItem {
                label: "partial",
                preview: "∂",
                snippet: r"\partial",
                hint: r"\partial",
            },
        ],
    },
];

/// Converts common LaTeX math syntax into clean, readable Unicode math text
/// for fast GPU-native preview rendering.
pub fn format_latex_math(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let mut out = String::with_capacity(trimmed.len());
    let chars: Vec<char> = trimmed.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        match chars[i] {
            '\\' => {
                i += 1;
                if i >= chars.len() {
                    break;
                }
                match chars[i] {
                    '\\' => {
                        out.push('\n');
                        i += 1;
                    }
                    ',' | ';' | ':' | ' ' => {
                        out.push(' ');
                        i += 1;
                    }
                    '!' => {
                        i += 1;
                    }
                    '{' | '}' | '%' | '$' | '&' | '#' | '_' => {
                        out.push(chars[i]);
                        i += 1;
                    }
                    c if c.is_ascii_alphabetic() => {
                        let start = i;
                        while i < chars.len() && chars[i].is_ascii_alphabetic() {
                            i += 1;
                        }
                        let cmd: String = chars[start..i].iter().collect();
                        handle_command(&cmd, &chars, &mut i, &mut out);
                    }
                    other => {
                        out.push(other);
                        i += 1;
                    }
                }
            }
            '^' => {
                i += 1;
                let arg = parse_script_arg(&chars, &mut i);
                let formatted = format_latex_math(&arg);
                if let Some(sup) = to_superscript(&formatted) {
                    out.push_str(&sup);
                } else {
                    out.push('^');
                    if formatted.chars().count() > 1 {
                        out.push('(');
                        out.push_str(&formatted);
                        out.push(')');
                    } else {
                        out.push_str(&formatted);
                    }
                }
            }
            '_' => {
                i += 1;
                let arg = parse_script_arg(&chars, &mut i);
                let formatted = format_latex_math(&arg);
                if let Some(sub) = to_subscript(&formatted) {
                    out.push_str(&sub);
                } else {
                    out.push('_');
                    if formatted.chars().count() > 1 {
                        out.push('(');
                        out.push_str(&formatted);
                        out.push(')');
                    } else {
                        out.push_str(&formatted);
                    }
                }
            }
            '{' | '}' => {
                i += 1;
            }
            '&' => {
                out.push_str("  ");
                i += 1;
            }
            '\n' => {
                if !out.ends_with('\n') && !out.is_empty() {
                    out.push(' ');
                }
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }

    collapse_spaces(&out)
}

fn handle_command(cmd: &str, chars: &[char], i: &mut usize, out: &mut String) {
    match cmd {
        "frac" | "dfrac" | "tfrac" => {
            let num = format_latex_math(&parse_group_or_token(chars, i));
            let den = format_latex_math(&parse_group_or_token(chars, i));
            let wrap = |s: &str| {
                if s.contains(' ') || s.contains('+') || s.contains('-') {
                    format!("({s})")
                } else {
                    s.to_string()
                }
            };
            out.push_str(&format!("{}/{}", wrap(&num), wrap(&den)));
        }
        "sqrt" => {
            skip_spaces(chars, i);
            let mut root_idx = None;
            if *i < chars.len() && chars[*i] == '[' {
                *i += 1;
                let start = *i;
                while *i < chars.len() && chars[*i] != ']' {
                    *i += 1;
                }
                root_idx = Some(chars[start..*i].iter().collect::<String>());
                if *i < chars.len() {
                    *i += 1;
                }
            }
            let body = format_latex_math(&parse_group_or_token(chars, i));
            if let Some(n) = root_idx {
                let n_fmt = format_latex_math(&n);
                if let Some(sup) = to_superscript(&n_fmt) {
                    out.push_str(&sup);
                } else {
                    out.push_str(&n_fmt);
                }
            }
            out.push('√');
            if body.chars().count() > 1 {
                out.push('(');
                out.push_str(&body);
                out.push(')');
            } else {
                out.push_str(&body);
            }
        }
        "text" | "mathrm" | "mathbf" | "mathit" | "mathsf" | "operatorname" => {
            let arg = parse_group_or_token(chars, i);
            out.push_str(&arg);
        }
        "mathbb" => {
            let arg = parse_group_or_token(chars, i);
            for c in arg.chars() {
                out.push(match c {
                    'R' => 'ℝ',
                    'N' => 'ℕ',
                    'Z' => 'ℤ',
                    'Q' => 'ℚ',
                    'C' => 'ℂ',
                    'E' => '𝔼',
                    'P' => 'ℙ',
                    other => other,
                });
            }
        }
        "hat" => {
            let arg = format_latex_math(&parse_group_or_token(chars, i));
            out.push_str(&arg);
            out.push('\u{0302}');
        }
        "bar" | "overline" => {
            let arg = format_latex_math(&parse_group_or_token(chars, i));
            out.push_str(&arg);
            out.push('\u{0304}');
        }
        "vec" => {
            let arg = format_latex_math(&parse_group_or_token(chars, i));
            out.push_str(&arg);
            out.push('\u{20D7}');
        }
        "left" | "right" | "big" | "Big" | "bigg" | "Bigg" => {
            skip_spaces(chars, i);
            if *i < chars.len() && chars[*i] == '.' {
                *i += 1;
            }
        }
        "begin" => {
            let env = parse_group_or_token(chars, i);
            match env.as_str() {
                "pmatrix" => out.push('('),
                "bmatrix" => out.push('['),
                "vmatrix" => out.push('|'),
                "Bmatrix" | "cases" => out.push('{'),
                _ => {}
            }
        }
        "end" => {
            let env = parse_group_or_token(chars, i);
            match env.as_str() {
                "pmatrix" => out.push(')'),
                "bmatrix" => out.push(']'),
                "vmatrix" => out.push('|'),
                "Bmatrix" => out.push('}'),
                _ => {}
            }
        }
        "quad" => out.push_str("  "),
        "qquad" => out.push_str("    "),
        _ => {
            if let Some(sym) = latex_symbol(cmd) {
                out.push_str(sym);
            } else {
                out.push_str(cmd);
            }
        }
    }
}

fn latex_symbol(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        // Lowercase Greek
        "alpha" => "α",
        "beta" => "β",
        "gamma" => "γ",
        "delta" => "δ",
        "epsilon" | "varepsilon" => "ε",
        "zeta" => "ζ",
        "eta" => "η",
        "theta" | "vartheta" => "θ",
        "iota" => "ι",
        "kappa" => "κ",
        "lambda" => "λ",
        "mu" => "μ",
        "nu" => "ν",
        "xi" => "ξ",
        "pi" | "varpi" => "π",
        "rho" | "varrho" => "ρ",
        "sigma" | "varsigma" => "σ",
        "tau" => "τ",
        "upsilon" => "υ",
        "phi" | "varphi" => "φ",
        "chi" => "χ",
        "psi" => "ψ",
        "omega" => "ω",
        // Uppercase Greek
        "Gamma" => "Γ",
        "Delta" => "Δ",
        "Theta" => "Θ",
        "Lambda" => "Λ",
        "Xi" => "Ξ",
        "Pi" => "Π",
        "Sigma" => "Σ",
        "Upsilon" => "Υ",
        "Phi" => "Φ",
        "Psi" => "Ψ",
        "Omega" => "Ω",
        // Operators & calculus
        "sum" => "∑",
        "prod" => "∏",
        "int" => "∫",
        "iint" => "∬",
        "iiint" => "∭",
        "oint" => "∮",
        "partial" => "∂",
        "nabla" => "∇",
        "infty" => "∞",
        "pm" => "±",
        "mp" => "∓",
        "times" => "×",
        "div" => "÷",
        "cdot" | "centerdot" => "·",
        "cdots" => "⋯",
        "ldots" | "dots" => "…",
        "vdots" => "⋮",
        "ddots" => "⋱",
        "circ" => "∘",
        "bullet" => "•",
        "star" => "⋆",
        "oplus" => "⊕",
        "otimes" => "⊗",
        // Relations
        "leq" | "le" => "≤",
        "geq" | "ge" => "≥",
        "neq" | "ne" => "≠",
        "approx" => "≈",
        "equiv" => "≡",
        "sim" => "∼",
        "simeq" => "≃",
        "cong" => "≅",
        "propto" => "∝",
        "ll" => "≪",
        "gg" => "≫",
        "perp" => "⊥",
        "parallel" => "∥",
        // Set & logic
        "in" => "∈",
        "notin" => "∉",
        "ni" => "∋",
        "subset" => "⊂",
        "subseteq" => "⊆",
        "supset" => "⊃",
        "supseteq" => "⊇",
        "cup" => "∪",
        "cap" => "∩",
        "emptyset" | "varnothing" => "∅",
        "forall" => "∀",
        "exists" => "∃",
        "neg" | "lnot" => "¬",
        "land" | "wedge" => "∧",
        "lor" | "vee" => "∨",
        "therefore" => "∴",
        "because" => "∵",
        // Arrows
        "to" | "rightarrow" => "→",
        "leftarrow" | "gets" => "←",
        "leftrightarrow" => "↔",
        "Rightarrow" | "implies" => "⇒",
        "Leftarrow" => "⇐",
        "Leftrightarrow" | "iff" => "⇔",
        "mapsto" => "↦",
        "uparrow" => "↑",
        "downarrow" => "↓",
        // Functions
        "lim" => "lim",
        "sin" => "sin",
        "cos" => "cos",
        "tan" => "tan",
        "log" => "log",
        "ln" => "ln",
        "exp" => "exp",
        "max" => "max",
        "min" => "min",
        "det" => "det",
        "arg" => "arg",
        "deg" => "°",
        "angle" => "∠",
        "ell" => "ℓ",
        "hbar" => "ℏ",
        "Re" => "ℜ",
        "Im" => "ℑ",
        _ => return None,
    })
}

fn skip_spaces(chars: &[char], i: &mut usize) {
    while *i < chars.len() && chars[*i].is_whitespace() {
        *i += 1;
    }
}

fn parse_group_or_token(chars: &[char], i: &mut usize) -> String {
    skip_spaces(chars, i);
    if *i >= chars.len() {
        return String::new();
    }
    if chars[*i] == '{' {
        *i += 1;
        let mut depth = 1usize;
        let start = *i;
        while *i < chars.len() && depth > 0 {
            match chars[*i] {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            if depth > 0 {
                *i += 1;
            }
        }
        let content: String = chars[start..*i].iter().collect();
        if *i < chars.len() && chars[*i] == '}' {
            *i += 1;
        }
        content
    } else if chars[*i] == '\\' {
        let start = *i;
        *i += 1;
        while *i < chars.len() && chars[*i].is_ascii_alphabetic() {
            *i += 1;
        }
        chars[start..*i].iter().collect()
    } else {
        let ch = chars[*i];
        *i += 1;
        ch.to_string()
    }
}

fn parse_script_arg(chars: &[char], i: &mut usize) -> String {
    parse_group_or_token(chars, i)
}

fn to_superscript(s: &str) -> Option<String> {
    if s.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let mapped = match c {
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            '9' => '⁹',
            '+' => '⁺',
            '-' => '⁻',
            '=' => '⁼',
            '(' => '⁽',
            ')' => '⁾',
            'n' => 'ⁿ',
            'i' => 'ⁱ',
            'x' => 'ˣ',
            'y' => 'ʸ',
            'a' => 'ᵃ',
            'b' => 'ᵇ',
            'c' => 'ᶜ',
            'd' => 'ᵈ',
            'e' => 'ᵉ',
            'k' => 'ᵏ',
            'm' => 'ᵐ',
            'o' => 'ᵒ',
            'p' => 'ᵖ',
            'r' => 'ʳ',
            's' => 'ˢ',
            't' => 'ᵗ',
            ' ' => ' ',
            _ => return None,
        };
        out.push(mapped);
    }
    Some(out)
}

fn to_subscript(s: &str) -> Option<String> {
    if s.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let mapped = match c {
            '0' => '₀',
            '1' => '₁',
            '2' => '₂',
            '3' => '₃',
            '4' => '₄',
            '5' => '₅',
            '6' => '₆',
            '7' => '₇',
            '8' => '₈',
            '9' => '₉',
            '+' => '₊',
            '-' => '₋',
            '=' => '₌',
            '(' => '₍',
            ')' => '₎',
            'a' => 'ₐ',
            'e' => 'ₑ',
            'h' => 'ₕ',
            'i' => 'ᵢ',
            'j' => 'ⱼ',
            'k' => 'ₖ',
            'l' => 'ₗ',
            'm' => 'ₘ',
            'n' => 'ₙ',
            'o' => 'ₒ',
            'p' => 'ₚ',
            'r' => 'ᵣ',
            's' => 'ₛ',
            't' => 'ₜ',
            'u' => 'ᵤ',
            'v' => 'ᵥ',
            'x' => 'ₓ',
            ' ' => ' ',
            _ => return None,
        };
        out.push(mapped);
    }
    Some(out)
}

fn collapse_spaces(s: &str) -> String {
    let mut lines = Vec::new();
    for line in s.lines() {
        let mut collapsed = String::with_capacity(line.len());
        let mut prev_space = false;
        for ch in line.trim().chars() {
            if ch == ' ' {
                if !prev_space {
                    collapsed.push(' ');
                    prev_space = true;
                }
            } else {
                collapsed.push(ch);
                prev_space = false;
            }
        }
        lines.push(collapsed);
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_common_latex_expressions() {
        assert_eq!(format_latex_math("E = mc^2"), "E = mc²");
        assert_eq!(format_latex_math(r"\alpha + \beta \leq \infty"), "α + β ≤ ∞");
        assert_eq!(format_latex_math(r"\frac{a + b}{c}"), "(a + b)/c");
        assert_eq!(format_latex_math(r"\sqrt{x^2 + 1}"), "√(x² + 1)");
        assert_eq!(format_latex_math(r"\sum_{i=1}^{n} x_i"), "∑ᵢ₌₁ⁿ xᵢ");
    }
}
