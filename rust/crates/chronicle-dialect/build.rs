use std::{env, fs, path::PathBuf};

fn keyword_identifier(word: &str) -> String {
    word.split(['_', '-'])
        .map(|part| {
            let lowercase = part.to_ascii_lowercase();
            let mut chars = lowercase.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect::<String>())
                .unwrap_or_default()
        })
        .collect()
}

/// Read a word list: one word per line, `#` comments, sorted in byte order, unique, well-formed.
fn read_word_list(path: &str) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let data = fs::read_to_string(path)?;
    let words: Vec<String> = data
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect();
    let well_formed = |word: &String| {
        word.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
            && word
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
    };
    if let Some(word) = words.iter().find(|word| !well_formed(word)) {
        return Err(format!("{path}: malformed word {word:?}").into());
    }
    if words.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(format!("{path} must be sorted and contain no duplicates").into());
    }
    Ok(words)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=data/keywords.txt");
    println!("cargo:rerun-if-changed=data/non_reserved.txt");

    let data = fs::read_to_string("data/keywords.txt")?;
    let words = data
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect::<Vec<_>>();

    if words.iter().any(|word| {
        !word.bytes().all(|byte| {
            byte.is_ascii_uppercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
        }) || !word.as_bytes()[0].is_ascii_uppercase()
    }) {
        return Err(
            "keyword data contains a spelling that cannot be emitted as a Rust keyword entry"
                .into(),
        );
    }
    if words.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err("keyword data must be sorted and contain no duplicates".into());
    }

    let entries = words
        .iter()
        .map(|word| format!("(\"{word}\", {}),", keyword_identifier(word)))
        .collect::<Vec<_>>()
        .join("\n            ");
    let generated = format!(
        r#"macro_rules! for_all_keywords {{
    ($callback:ident) => {{
        $callback!([
            {entries}
        ]);
    }};
}}
"#
    );

    let non_reserved = read_word_list("data/non_reserved.txt")?;
    if let Some(word) = non_reserved
        .iter()
        .find(|word| words.iter().any(|reserved| *reserved == word.as_str()))
    {
        return Err(format!("{word} is in both keywords.txt and non_reserved.txt").into());
    }
    let non_reserved_entries = non_reserved
        .iter()
        .map(|word| format!("\"{word}\","))
        .collect::<Vec<_>>()
        .join("\n    ");
    let generated_non_reserved = format!(
        "/// SQL non-reserved words (sorted), generated from `data/non_reserved.txt`.\npub(crate) const NON_RESERVED: &[&str] = &[\n    {non_reserved_entries}\n];\n"
    );

    let output = PathBuf::from(env::var_os("OUT_DIR").ok_or("OUT_DIR is not set")?);
    fs::write(output.join("keywords.rs"), generated)?;
    fs::write(output.join("non_reserved.rs"), generated_non_reserved)?;
    Ok(())
}
