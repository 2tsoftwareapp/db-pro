use db_pro_ui::query::QueryDocument;
use db_pro_ui::editor::{EditorSnapshot, SelectionRange, SqlDialect};
use db_pro_ui::query;
use db_pro_core::application::DelimitedSafety;
fn close_completion(doc: &mut QueryDocument) { doc.completion.close(); }
mod exported { use super::*;
pub(super) fn escape_delimited_field_with(
    value: &str,
    delimiter: char,
    safety: DelimitedSafety,
) -> String {
    let value = db_pro_core::application::guard_csv_field_with(value, safety);
    if safety == DelimitedSafety::Raw {
        // #593: the clipboard path must round-trip byte for byte. RFC-4180
        // quoting would double every `"` in a JSON/HTML-looking value, so a
        // paste into an editor, chat or `psql` no longer matches the cell.
        return value.into_owned();
    }
    if value.contains(delimiter) || value.contains('"') || value.contains('\n') || value.contains('\r') {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

}
fn word_at(text: &str, offset: usize) -> Option<String> {
    let rest = text.get(offset..)?;
    let start = rest.find(|ch: char| ch.is_alphanumeric() || ch == '_')?;
    let word: String = rest[start..]
        .chars()
        .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
        .collect();
    (!word.is_empty()).then_some(word)
}

/// First ASCII-case-insensitive occurrence of `token` in `haystack`.
fn find_token_ci(haystack: &str, token: &str) -> Option<usize> {
    if token.is_empty() || haystack.len() < token.len() {
        return None;
    }
    haystack
        .char_indices()
        .map(|(offset, _)| offset)
        .find(|&offset| {
            haystack
                .get(offset..offset + token.len())
                .is_some_and(|slice| slice.eq_ignore_ascii_case(token))
        })
}

fn format_whole_document(doc: &mut QueryDocument, dialect: SqlDialect) -> bool {
    let original_text = doc.buffer.slice(0, doc.buffer.len_bytes()).to_owned();
    let trimmed = original_text.trim();
    let formatted_text = crate::query::sql_format::format_sql_for_dialect(trimmed, dialect);
    if formatted_text == trimmed {
        return false;
    }

    // Formatting collapses the document into many lines, so the original line
    // index no longer identifies anything (#605). Anchor the caret on the word
    // it was in, and fall back to the old line/column mapping when the word has
    // no counterpart in the formatted text.
    if let Some(token) = word_at(&original_text, doc.cursor.offset) {
        if let Some(offset) = find_token_ci(&formatted_text, &token) {
            doc.buffer.replace_with_snapshot(
                0,
                doc.buffer.len_bytes(),
                &formatted_text,
                EditorSnapshot {
                    cursor_offset: doc.cursor.offset,
                    anchor_offset: doc.selection.anchor,
                },
                EditorSnapshot {
                    cursor_offset: offset,
                    anchor_offset: offset,
                },
            );
            doc.cursor.set_offset(&doc.buffer, offset);
            doc.selection = SelectionRange::new(offset, offset);
            close_completion(doc);
            doc.invalidate_prediction();
            return true;
        }
    }
    let (line, col) = doc.buffer.offset_to_line_col(doc.cursor.offset);
    let mut cursor_after = formatted_text.len();
    let mut byte_acc = 0usize;
    for (index, text_line) in formatted_text.split('\n').enumerate() {
        if index == line {
            let col_bytes = text_line
                .char_indices()
                .nth(col)
                .map(|(offset, _)| offset)
                .unwrap_or(text_line.len());
            cursor_after = byte_acc + col_bytes;
            break;
        }
        byte_acc += text_line.len() + 1;
    }

    doc.buffer.replace_with_snapshot(
        0,
        doc.buffer.len_bytes(),
        &formatted_text,
        EditorSnapshot {
            cursor_offset: doc.cursor.offset,
            anchor_offset: doc.selection.anchor,
        },
        EditorSnapshot {
            cursor_offset: cursor_after,
            anchor_offset: cursor_after,
        },
    );
    doc.cursor.set_offset(&doc.buffer, cursor_after);
    doc.selection = SelectionRange::new(cursor_after, cursor_after);
    close_completion(doc);
    doc.invalidate_prediction();
    doc.reanalyze(dialect);
    doc.search.update_matches(doc.buffer.text());
    doc.dirty = true;
    true
}


fn main() {
 for input in ["a,b", "a\nb", "a\"b"] {
  let actual=exported::escape_delimited_field_with(input,',',DelimitedSafety::Raw);
  println!("CSV field {:?} => {:?}; row={:?}",input,actual,format!("id,payload\n1,{actual}"));
 }
 let sql="select 1                                                  from users; select 2 from orders;";
 for token in ["orders"] {
  let mut doc=QueryDocument::new("review","review",sql);
  let pos=sql.find(token).unwrap();doc.cursor.set_offset(&doc.buffer,pos);doc.selection=SelectionRange::point(pos);
  let changed=format_whole_document(&mut doc,SqlDialect::Postgres);
  let before=doc.resolve_executable_sql();
  println!("FORMAT token={token:?} changed={changed} buffer_version={} analysis_version={} caret={} stale_sql={:?} text={:?}",doc.buffer.version(),doc.analysis.version,doc.cursor.offset,before.0,doc.text());
  doc.reanalyze(SqlDialect::Postgres);
  println!("FORMAT refreshed_sql={:?}",doc.resolve_executable_sql().0);
 }
}
