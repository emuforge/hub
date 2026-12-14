//! **The API's documentation** (`/hub/`): one page, made from the same OpenAPI document that is
//! served beside it (`forge_lab::api::openapi`), so it says what is served. Every endpoint, what it
//! is, a link to a real file of it, and every type that it gives, field by field. It has no script,
//! and the site's look (`/assets/site.css`, which the site serves from the same origin).

use std::fmt::Write as _;

use forge_lab::api::Status;
use serde_json::Value;

/// Text made safe in an element or a quoted attribute.
fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// A comment from the code as words in a page: its lines joined, `code` as code, and the
/// brackets of Rust's links taken out.
fn words(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = text.replace("[`", "`").replace("`]", "`");
    let text =
        text.replace("crate::data::", "").replace("crate::report::", "").replace("crate::", "");
    let mut out = String::new();
    for (n, part) in esc(&text).split('`').enumerate() {
        if n % 2 == 1 {
            let _ = write!(out, "<code>{part}</code>");
        } else {
            out.push_str(part);
        }
    }
    out
}

/// A value as it is written in the files: text without its quotes.
fn value_text(value: &Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), str::to_owned)
}

/// The name of a schema that `$ref` points to.
fn named(reference: &str) -> &str {
    reference.rsplit('/').next().unwrap_or(reference)
}

/// A field's type, in words, with links to the types that the page describes.
fn kind(schema: &Value) -> String {
    if let Some(reference) = schema["$ref"].as_str() {
        let name = esc(named(reference));
        return format!("<a href=\"#{name}\">{name}</a>");
    }
    if let Some([one]) = schema["allOf"].as_array().map(Vec::as_slice) {
        return kind(one);
    }
    // A value or nothing: `anyOf` it and `null`
    if let Some(any) = schema["anyOf"].as_array() {
        let null = |s: &Value| s["enum"].as_array().is_some_and(|e| e.iter().all(Value::is_null));
        let kinds: Vec<String> = any.iter().filter(|s| !null(s)).map(kind).collect();
        let or_null = if any.iter().any(null) { " or null" } else { "" };
        return format!("{}{or_null}", kinds.join(" or "));
    }
    let base = match schema["type"].as_str() {
        Some("array") => format!("list of {}", kind(&schema["items"])),
        Some("integer") => "whole number".to_owned(),
        Some("number") => "number".to_owned(),
        Some("boolean") => "true or false".to_owned(),
        Some("string") => "text".to_owned(),
        Some(other) => esc(other),
        None => "any".to_owned(),
    };
    if schema["nullable"].as_bool() == Some(true) { format!("{base} or null") } else { base }
}

/// One type: its fields, or the values that it can have.
fn schema(name: &str, schema: &Value, out: &mut String) {
    let name = esc(name);
    let _ = write!(out, "<h3 id=\"{name}\">{name}</h3>");
    if let Some(about) = schema["description"].as_str() {
        let _ = write!(out, "<p>{}</p>", words(about));
    }
    if let Some(values) = schema["oneOf"].as_array() {
        out.push_str(
            "<div class=\"wide\"><table class=\"fields\"><tr><th>Value<th>What it means</tr>",
        );
        for value in values {
            for one in value["enum"].as_array().into_iter().flatten() {
                let _ = write!(
                    out,
                    "<tr><td><code>{}</code><td>{}</tr>",
                    esc(&value_text(one)),
                    words(value["description"].as_str().unwrap_or(""))
                );
            }
        }
        out.push_str("</table></div>");
        return;
    }
    if let Some(values) = schema["enum"].as_array() {
        let list: Vec<String> =
            values.iter().map(|v| format!("<code>{}</code>", esc(&value_text(v)))).collect();
        let _ = write!(out, "<p>One of {}.</p>", list.join(", "));
        return;
    }
    let Some(fields) = schema["properties"].as_object() else { return };
    let required: Vec<&str> = schema["required"]
        .as_array()
        .map(|r| r.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    out.push_str(
        "<div class=\"wide\"><table class=\"fields\"><tr><th>Field<th>Type<th>What it is</tr>",
    );
    for (field, about) in fields {
        let missing =
            if required.contains(&field.as_str()) { "" } else { " <small>can be left out</small>" };
        let _ = write!(
            out,
            "<tr><td><code>{}</code><td>{}{missing}<td>{}</tr>",
            esc(field),
            kind(about),
            words(about["description"].as_str().unwrap_or("")),
        );
    }
    out.push_str("</table></div>");
}

/// The page. `examples` gives a real path for each path with `{emulator}` or `{id}` in it, when
/// there is one.
pub fn page(openapi: &Value, status: &Status, examples: &dyn Fn(&str) -> Option<String>) -> String {
    let server = openapi["servers"][0]["url"].as_str().unwrap_or("/hub/api/v1");
    let base = server.find("/hub/").map_or(server, |at| &server[at..]);
    let mut main = String::new();
    let _ = write!(
        main,
        "<h1>Hub API</h1><p class=\"lead\">{}</p>\
         <div class=\"facts\"><div><b>{}</b>emulators</div><div><b>{}</b>titles</div><div><b>{}</b>batches of results</div></div>\
         <p class=\"dim\">Made {} UTC from every emulator's compatibility database, and again every 15 minutes. \
         The newest results are from {}. <a href=\"{base}/status.json\">status.json</a> says so too.</p>\
         <div class=\"box\"><p>Every endpoint is a static JSON file under <code>{}</code>. There is no key, and any web page can fetch them. \
         The <a href=\"{base}/openapi.json\">OpenAPI document</a> describes them for programs, and this page is made from it. \
         Both are made from the types that the hub writes, in <a href=\"https://github.com/emuforge/forge/blob/main/src/api.rs\">forge's api.rs</a>, \
         so what is described is what is served.</p></div>",
        words(openapi["info"]["description"].as_str().unwrap_or("")),
        status.emulators,
        status.titles,
        status.batches,
        esc(&status.made.replace('T', " ").replace('Z', "")),
        status.updated.as_deref().map_or_else(|| "nowhere yet".to_owned(), esc),
        esc(server),
    );
    // In the order that forge lists them, which the document's map does not keep
    let paths: Vec<(&str, &Value)> = forge_lab::api::ENDPOINTS
        .iter()
        .filter_map(|e| Some((e.path, openapi["paths"].get(e.path)?.get("get")?)))
        .collect();
    let mut groups: Vec<&str> = Vec::new();
    for (_, get) in &paths {
        let group = get["tags"][0].as_str().unwrap_or("");
        if !groups.contains(&group) {
            groups.push(group);
        }
    }
    main.push_str("<h2>Endpoints</h2>");
    for group in groups {
        let _ = write!(main, "<h3>{}</h3>", esc(group));
        for &(path, get) in &paths {
            if get["tags"][0].as_str() != Some(group) {
                continue;
            }
            let id = esc(get["operationId"].as_str().unwrap_or(""));
            let gives = &get["responses"]["200"]["content"]["application/json"]["schema"];
            let _ = write!(
                main,
                "<div class=\"box\" id=\"{id}\"><h4>{}</h4><pre class=\"run\"><code>GET {}{}</code></pre><p>{}</p><p>Gives: {}.</p>",
                esc(get["summary"].as_str().unwrap_or("")),
                esc(base),
                esc(path),
                words(get["description"].as_str().unwrap_or("")),
                kind(gives),
            );
            let parameters = get["parameters"].as_array().cloned().unwrap_or_default();
            if !parameters.is_empty() {
                main.push_str("<ul>");
                for p in &parameters {
                    let _ = write!(
                        main,
                        "<li><code>{{{}}}</code>: {}",
                        esc(p["name"].as_str().unwrap_or("")),
                        words(p["description"].as_str().unwrap_or(""))
                    );
                }
                main.push_str("</ul>");
            }
            let example =
                if parameters.is_empty() { Some(path.to_owned()) } else { examples(path) };
            if let Some(example) = example {
                let to = format!("{base}{example}");
                let _ =
                    write!(main, "<p>Example: <a href=\"{0}\"><code>{0}</code></a></p>", esc(&to));
            }
            main.push_str("</div>");
        }
    }
    main.push_str("<h2>Types</h2><p>What the endpoints give, field by field. A field that <em>can be left out</em> is not in the file when it has no value.</p>");
    if let Some(schemas) = openapi["components"]["schemas"].as_object() {
        for (name, about) in schemas {
            schema(name, about, &mut main);
        }
    }
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src 'self'; style-src 'self'; base-uri 'none'; form-action 'none'\">\n\
         <title>Hub API | emuforge</title>\n<meta name=\"description\" content=\"emuforge's API: what its emulators do with games, as static JSON.\">\n\
         <link rel=\"stylesheet\" href=\"/assets/site.css\">\n<link rel=\"icon\" href=\"/assets/emuforge-icon.svg\" type=\"image/svg+xml\">\n\
         <header class=\"w top\"><a href=\"/\"><picture><source srcset=\"/assets/emuforge-text.svg\" media=\"(prefers-color-scheme: dark)\"><img src=\"/assets/emuforge-text-light.svg\" alt=\"emuforge\" width=\"160\" height=\"40\"></picture></a>\
         <nav aria-label=\"Site\"><a href=\"/#start\">Get started</a><a href=\"/play/\">Play and report</a><a href=\"/#emulators\">Emulators</a><a href=\"https://github.com/emuforge\">GitHub</a><a href=\"/hub/\" aria-current=\"page\">Hub API</a></nav>\
         <a class=\"discord-btn discord-top\" href=\"https://discord.gg/hC8Cc9KpP\"><svg class=\"discord-icon\" viewBox=\"0 0 127.14 96.36\" width=\"18\" height=\"14\" aria-hidden=\"true\"><path fill=\"currentColor\" d=\"M107.7,8.07A105.15,105.15,0,0,0,81.47,0a72.06,72.06,0,0,0-3.36,6.83A97.68,97.68,0,0,0,49,6.83,72.37,72.37,0,0,0,45.64,0,105.89,105.89,0,0,0,19.39,8.09C2.79,32.65-1.71,56.6.54,80.21h0A105.73,105.73,0,0,0,32.71,96.36,77.7,77.7,0,0,0,39.6,85.25a68.42,68.42,0,0,1-10.85-5.18c.91-.66,1.8-1.34,2.66-2a75.57,75.57,0,0,0,64.32,0c.87.71,1.76,1.39,2.66,2a68.68,68.68,0,0,1-10.87,5.19,77,77,0,0,0,6.89,11.1A105.25,105.25,0,0,0,126.6,80.22h0C129.24,52.84,122.09,29.11,107.7,8.07ZM42.45,65.69C36.18,65.69,31,60,31,53s5-12.74,11.43-12.74S54,46,53.89,53,48.84,65.69,42.45,65.69Zm42.24,0C78.41,65.69,73.25,60,73.25,53s5-12.74,11.44-12.74S96.23,46,96.12,53,91.08,65.69,84.69,65.69Z\"/></svg>Discord</a></header>\n\
         <main class=\"w\">{main}</main>\n<footer><div class=\"w\">The hub is made by <a href=\"https://github.com/emuforge/hub\">emuforge/hub</a> from the emulators' compatibility databases.</div></footer>\n</html>\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status() -> Status {
        Status {
            made: "2026-12-07T01:02:03Z".into(),
            emulators: 2,
            titles: 30,
            batches: 4,
            updated: Some("2026-12-07".into()),
        }
    }

    #[test]
    fn the_page_has_every_endpoint_an_example_of_each_and_every_type() {
        let doc = forge_lab::api::openapi("https://emuforge.org/hub/api/v1");
        let example =
            |path: &str| Some(path.replace("{emulator}", "sgemu").replace("{id}", "monaco-gp"));
        let html = page(&doc, &status(), &example);
        for e in forge_lab::api::ENDPOINTS {
            assert!(html.contains(&format!("id=\"{}\"", e.id)), "{}", e.id);
            assert!(html.contains(&format!("GET /hub/api/v1{}", esc(e.path))), "{}", e.path);
        }
        assert!(html.contains("<a href=\"/hub/api/v1/sgemu/titles/monaco-gp.json\">"));
        assert!(html.contains("<h3 id=\"Detail\">Detail</h3>"));
        assert!(html.contains("<a href=\"#Entry\">Entry</a>"), "a field links to its type");
        assert!(html.contains("<td><code>in-game</code>"), "a stage's values are listed");
        assert!(html.contains("Made 2026-12-07 01:02:03 UTC"));
        assert!(html.contains("<a href=\"/hub/\" aria-current=\"page\">Hub API</a>"));
        assert!(html.contains(
            "<a class=\"discord-btn discord-top\" href=\"https://discord.gg/hC8Cc9KpP\">"
        ));
        assert!(!html.contains("[`"), "Rust's links are taken out");
        assert!(!html.contains("crate::"), "and their paths");
        assert!(!html.contains("<td>any"), "every field has a type");
        assert!(html.contains("<a href=\"#Stage\">Stage</a> or null"));
    }

    #[test]
    fn words_from_the_code_are_safe_and_have_their_code() {
        assert_eq!(
            words("A <b> and\n  `x` [`Y::z`]."),
            "A &lt;b&gt; and <code>x</code> <code>Y::z</code>."
        );
    }
}
