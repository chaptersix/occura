pub fn string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out += "\\\"",
            '\\' => out += "\\\\",
            '\n' => out += "\\n",
            c if (c as u32) < 0x20 => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}

pub fn strings<S: AsRef<str>>(all: &[S]) -> String {
    let all: Vec<_> = all.iter().map(|text| string(text.as_ref())).collect();
    format!("[{}]", all.join(","))
}

pub fn component(master: Option<&(String, bool, u32)>) -> String {
    match master {
        None => "null".into(),
        Some((lines, cancelled, sequence)) => {
            let mut out = lines.clone();
            if *sequence > 0 {
                out += &format!("\nSEQUENCE:{sequence}");
            }
            if *cancelled {
                out += "\nSTATUS:CANCELLED";
            }
            string(&out)
        }
    }
}
