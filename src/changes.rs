//! Which actor types of a program a new version of its source changes.
//!
//! Both versions are compiled, and for each actor type everything is compared
//! that its code can reach: its own functions, shared ones, constants and the
//! descriptions of its state and messages. In the compiler's LLVM IR all of these
//! refer to each other by name. Names of internal symbols are numbered as the
//! search meets them, so a change somewhere else in the program does not count.
//!
//! What cannot be followed counts as changed or is an error, never as unchanged.

use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const ACTOR_COUNT: &str = "oreslang_source_mail_actor_count_v1";
const ACTOR_TABLE: &str = "oreslang_source_mail_actor_table_v1";
/// Exported tables with one row for each actor type, in the same order.
const TABLES: [&str; 4] = [
    ACTOR_TABLE,
    "atto_source_mail_contract_table_v1",
    "atto_source_mail_schema_table_v1",
    "atto_source_mail_arguments_v1",
];
/// Calls with one of these in their name can take an actor type by its position.
const BY_POSITION: [&str; 7] = ["spawn", "target", "broadcast", "pool", "pipe", "http", "actor"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Changed,
    Unchanged,
    Added,
    Removed,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Changes {
    /// In the order of the new version, then those that it no longer has.
    pub actors: Vec<(String, State)>,
    /// `main` and all it can reach, other than actors. A running process keeps
    /// the one it was started with.
    pub main: State,
}

/// Compare two programs with general actors, as LLVM IR of the same compiler.
pub fn compare(old: &str, new: &str) -> Result<Changes, String> {
    let (old, new) = (Program::parse(old).map_err(|e| format!("the old version: {e}"))?, Program::parse(new).map_err(|e| format!("the new version: {e}"))?);
    // While both begin with the same actor types, a position means the same type in both.
    let moved = old.actors.iter().zip(&new.actors).any(|(a, b)| a.name != b.name);
    let state = |a: [u8; 32], b: [u8; 32]| if a == b { State::Unchanged } else { State::Changed };
    let mut actors = Vec::new();
    for actor in &new.actors {
        actors.push((actor.name.clone(), match old.actors.iter().find(|a| a.name == actor.name) {
            Some(before) => state(old.digest(&before.rows, moved)?, new.digest(&actor.rows, moved)?),
            None => State::Added,
        }));
    }
    let gone = old.actors.iter().filter(|a| new.actors.iter().all(|b| a.name != b.name));
    actors.extend(gone.map(|a| (a.name.clone(), State::Removed)));
    Ok(Changes { actors, main: state(old.digest(&old.main, moved)?, new.digest(&new.main, moved)?) })
}

struct Actor {
    name: String,
    /// Its rows of all tables, as text that refers to symbols.
    rows: String,
}

struct Program<'a> {
    /// Constants and functions with a body, by name.
    items: HashMap<&'a str, &'a str>,
    /// Functions of the runtime, by name.
    imports: HashMap<&'a str, &'a str>,
    /// What belongs to no symbol, such as the target.
    common: Vec<&'a str>,
    actors: Vec<Actor>,
    main: String,
}

#[derive(Clone)]
enum Cell<'a> {
    Byte(u8),
    Symbol(&'a str),
}

impl<'a> Program<'a> {
    fn parse(ir: &'a str) -> Result<Self, String> {
        let (mut items, mut imports, mut common, mut exported) = (HashMap::new(), HashMap::new(), Vec::new(), Vec::new());
        let mut rest = ir;
        while !rest.is_empty() {
            let end = rest.find('\n').map_or(rest.len(), |at| at + 1);
            let line = rest[..end].trim_end();
            let mut taken = end;
            if line.is_empty() || line.starts_with(';') {
            } else if line.starts_with('@') || line.starts_with("define ") {
                let function = line.starts_with("define ");
                if function {
                    let body = line.ends_with('{').then(|| rest.find("\n}")).flatten().ok_or_else(|| strange(line))?;
                    taken = body + 2;
                }
                let name = symbols(line)?.first().map(|s| s.1).ok_or_else(|| strange(line))?;
                if items.insert(name, rest[..taken].trim_end()).is_some() {
                    return Err(format!("{name} is there twice"));
                }
                let constant = line[name.len() + 1..].strip_prefix(" = ");
                let internal = if function { line.starts_with("define internal ") } else { constant.is_some_and(|c| c.starts_with("internal constant ")) };
                if !internal {
                    if !function && !constant.is_some_and(|c| c.starts_with("constant ")) {
                        return Err(strange(line)); // such as a variable
                    }
                    exported.push((name, function));
                }
            } else if line.starts_with("declare ") {
                let name = symbols(line)?.first().map(|s| s.1).ok_or_else(|| strange(line))?;
                imports.insert(name, line);
            } else if ["!", "target ", "source_filename", "attributes "].iter().any(|start| line.starts_with(start)) {
                common.push(line);
            } else {
                return Err(strange(line));
            }
            rest = &rest[taken..];
        }
        let mut program = Self { items, imports, common, actors: Vec::new(), main: String::new() };
        let mut everywhere = String::new();
        for (name, function) in exported {
            if function {
                program.main += &format!("@{name}\n");
            } else if name != ACTOR_COUNT && !TABLES.contains(&name) {
                everywhere += &format!("@{name}\n"); // nobody knows which actors it is for
            }
        }
        program.main += &everywhere;
        program.read_actors(&everywhere)?;
        Ok(program)
    }

    fn read_actors(&mut self, everywhere: &str) -> Result<(), String> {
        let count = match self.items.contains_key(ACTOR_COUNT) {
            true => number(&self.cells(ACTOR_COUNT)?).ok_or("its number of actor types cannot be read")?,
            false => 0,
        };
        if count == 0 {
            return Err("it has no general actors".into());
        }
        let mut actors: Vec<Actor> = Vec::new();
        for table in TABLES {
            if !self.items.contains_key(table) {
                continue;
            }
            let cells = self.cells(table)?;
            let size = |cell: &Cell| if matches!(cell, Cell::Symbol(_)) { 8 } else { 1 };
            let total: usize = cells.iter().map(size).sum();
            if total / count * count != total {
                return Err(format!("{table} does not have {count} rows"));
            }
            let mut cells = cells.into_iter().peekable();
            for index in 0..count {
                let (mut row, mut length) = (Vec::new(), 0);
                while length < total / count {
                    let cell = cells.next().ok_or_else(|| strange(table))?;
                    length += size(&cell);
                    row.push(cell);
                }
                if length != total / count {
                    return Err(format!("{table} does not have {count} rows"));
                }
                if table == ACTOR_TABLE {
                    let name = self.name(&row).ok_or("the name of an actor type cannot be read")?;
                    if actors.iter().any(|a| a.name == name) {
                        return Err(format!("it has two actor types {name}"));
                    }
                    actors.push(Actor { name, rows: everywhere.into() });
                }
                let text = &mut actors.get_mut(index).ok_or("it has no table of actor types")?.rows;
                *text += table;
                for cell in &row {
                    *text += &match cell {
                        Cell::Byte(b) => format!(" {b}"),
                        Cell::Symbol(name) => format!(" @{name}"),
                    };
                }
                text.push('\n');
            }
        }
        self.actors = actors;
        Ok(())
    }

    /// A row begins with its version and size, the name, and the name's length.
    fn name(&self, row: &[Cell]) -> Option<String> {
        let at = row.iter().position(|cell| matches!(cell, Cell::Symbol(_)))?;
        let Cell::Symbol(symbol) = row[at] else { return None };
        let length = number(row.get(at + 1..at + 9)?)?;
        let bytes: Option<Vec<u8>> = self.cells(symbol).ok()?.iter().take(length).map(|c| if let Cell::Byte(b) = c { Some(*b) } else { None }).collect();
        let name = String::from_utf8(bytes?).ok()?;
        (name.len() == length && !name.is_empty() && !name.contains(char::is_control)).then_some(name)
    }

    /// The content of a constant.
    fn cells(&self, name: &str) -> Result<Vec<Cell<'a>>, String> {
        let item = *self.items.get(name).ok_or_else(|| format!("{name} is missing"))?;
        let value = item.split_once("constant ").and_then(|(_, value)| value.rsplit_once(", align ")).ok_or_else(|| strange(item))?.0;
        let value = match value.split_once("}> <{ ") {
            Some((_, fields)) => fields.strip_suffix(" }>").ok_or_else(|| strange(item))?,
            None => value,
        };
        let mut cells = Vec::new();
        for field in value.split(", ") {
            if let Some(symbol) = field.strip_prefix("ptr @") {
                cells.push(Cell::Symbol(symbol));
                continue;
            }
            let (kind, bytes) = field.strip_suffix('"').and_then(|f| f.split_once(" c\"")).ok_or_else(|| strange(field))?;
            let (mut bytes, mut length) = (bytes.bytes(), 0);
            while let Some(byte) = bytes.next() {
                cells.push(Cell::Byte(match byte {
                    b'\\' => {
                        let digits = [bytes.next(), bytes.next()].map(|d| d.and_then(|d| (d as char).to_digit(16)));
                        let [Some(high), Some(low)] = digits else { return Err(strange(field)) };
                        (high * 16 + low) as u8
                    }
                    byte => byte,
                }));
                length += 1;
            }
            if kind != format!("[{length} x i8]") {
                return Err(strange(field));
            }
        }
        Ok(cells)
    }

    /// Of `roots` and all they can reach.
    fn digest(&self, roots: &str, moved: bool) -> Result<[u8; 32], String> {
        let mut hash = Sha256::new();
        let mut numbers: BTreeMap<&str, usize> = BTreeMap::new();
        let mut queue: Vec<&str> = Vec::new();
        let mut used: BTreeSet<&str> = BTreeSet::new();
        let mut add = |text: &str, queue: &mut Vec<&'a str>| -> Result<(), String> {
            let mut from = 0;
            for (at, name) in symbols(text)? {
                hash.update(&text[from..at]);
                from = at + 1 + name.len();
                if let Some((&name, _)) = self.items.get_key_value(name) {
                    let next = numbers.len();
                    let number = *numbers.entry(name).or_insert_with(|| {
                        queue.push(name);
                        next
                    });
                    hash.update(format!("@{number}"));
                } else if let Some((&name, _)) = self.imports.get_key_value(name) {
                    used.insert(name);
                    hash.update(format!("@{name}"));
                } else {
                    return Err(format!("{name} is missing"));
                }
            }
            hash.update(&text[from..]);
            hash.update([0]);
            Ok(())
        };
        add(roots, &mut queue)?;
        let mut done = 0;
        while let Some(&name) = queue.get(done) {
            add(self.items[name], &mut queue)?;
            done += 1;
        }
        for name in &used {
            hash.update(self.imports[name]);
        }
        for line in &self.common {
            hash.update(line);
        }
        if moved && used.iter().any(|name| BY_POSITION.iter().any(|part| name.contains(part))) {
            for actor in &self.actors {
                hash.update([1]);
                hash.update(&actor.name);
            }
        }
        Ok(hash.finalize().into())
    }
}

fn number(cells: &[Cell]) -> Option<usize> {
    let bytes: Option<Vec<u8>> = cells.iter().map(|c| if let Cell::Byte(b) = c { Some(*b) } else { None }).collect();
    usize::try_from(u64::from_le_bytes(bytes?.try_into().ok()?)).ok().filter(|n| *n < 1 << 16)
}

/// Each `@name` and where it begins. Texts in quotes have none.
fn symbols(text: &str) -> Result<Vec<(usize, &str)>, String> {
    let (bytes, mut found, mut at, mut quoted) = (text.as_bytes(), Vec::new(), 0, false);
    while at < bytes.len() {
        match bytes[at] {
            b'"' => quoted = !quoted,
            b'@' if !quoted => {
                let length = bytes[at + 1..].iter().take_while(|b| b.is_ascii_alphanumeric() || b"_.$-".contains(b)).count();
                if length == 0 {
                    return Err(strange(text));
                }
                found.push((at, &text[at + 1..at + 1 + length]));
                at += length;
            }
            _ => {}
        }
        at += 1;
    }
    if quoted { Err(strange(text)) } else { Ok(found) }
}

fn strange(text: &str) -> String {
    format!("this tool cannot read the compiler's output: {}", text.chars().take(80).collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::compare;

    fn bytes(content: &[u8]) -> String {
        let hex: String = content.iter().map(|b| format!("\\{b:02X}")).collect();
        format!("[{} x i8] c\"{hex}\"", content.len())
    }

    /// A program in the form that atto-llvm writes: each actor has a function that calls `calls`.
    fn program(actors: &[(&str, &str)], more: &str) -> String {
        let (mut ir, mut types, mut values) = (String::from("; a program\n\n"), Vec::new(), Vec::new());
        let mut field = |value: String| {
            types.push(value.split(' ').next().filter(|t| *t == "ptr").map_or_else(|| value.split(" c\"").next().unwrap().to_string(), str::to_string));
            values.push(value);
        };
        for (i, (name, calls)) in actors.iter().enumerate() {
            ir += &format!("@name_{i} = internal constant {}, align 8\n", bytes(name.as_bytes()));
            ir += &format!("define internal i64 @step_{i}(i64 %v0) {{\nb0:\n  %v1 = call i64 @{calls}(i64 %v0)\n  ret i64 %v1\n}}\n\n");
            // The last bytes of one row and the first of the next are one field.
            field(bytes(if i == 0 { &[1, 0, 0, 0, 32, 0, 0, 0] } else { &[7, 7, 7, 7, 7, 7, 7, 7, 1, 0, 0, 0, 32, 0, 0, 0] }));
            field(format!("ptr @name_{i}"));
            field(bytes(&(name.len() as u64).to_le_bytes()));
            field(format!("ptr @step_{i}"));
        }
        field(bytes(&[7; 8]));
        ir += &format!("@oreslang_source_mail_actor_table_v1 = constant <{{ {} }}> <{{ {} }}>, align 8\n", types.join(", "), values.join(", "));
        ir += &format!("@oreslang_source_mail_actor_count_v1 = constant {}, align 8\n", bytes(&(actors.len() as u64).to_le_bytes()));
        ir += "declare i64 @rt_print(i64)\ndeclare i64 @rt_spawn(i64)\n";
        ir += "define i64 @main_resume(i64 %v0) {\n  ret i64 %v0\n}\n";
        ir + more
    }

    const SHARED: &str = "@text_0 = internal constant [2 x i8] c\"\\68\\69\", align 1
define internal i64 @shared(i64 %v0) {\n  %v1 = ptrtoint ptr @text_0 to i64\n  %v2 = call i64 @rt_print(i64 %v1)\n  ret i64 %v2\n}\n";

    fn names(old: &str, new: &str) -> String {
        let found = compare(old, new).unwrap();
        let mut text: Vec<_> = found.actors.iter().map(|(name, state)| format!("{name} {state:?}")).collect();
        text.push(format!("main {:?}", found.main));
        text.join(", ")
    }

    #[test]
    fn a_change_counts_for_every_actor_that_can_reach_it() {
        let actors = [("Cart", "shared"), ("Log", "rt_print")];
        let old = program(&actors, SHARED);
        assert_eq!(names(&old, &old), "Cart Unchanged, Log Unchanged, main Unchanged");
        // Through the function that it calls, to the text in that.
        assert_eq!(names(&old, &program(&actors, &SHARED.replace("\\69", "\\6F"))), "Cart Changed, Log Unchanged, main Unchanged");
        assert_eq!(names(&old, &program(&[actors[0], ("Log", "rt_spawn")], SHARED)), "Cart Unchanged, Log Changed, main Unchanged");
        // What a function of the runtime takes.
        assert_eq!(names(&old, &old.replace("declare i64 @rt_print(i64)", "declare i32 @rt_print(i64)")), "Cart Changed, Log Changed, main Unchanged");
        assert_eq!(names(&old, &old.replace("  ret i64 %v0\n", "  ret i64 1\n")), "Cart Unchanged, Log Unchanged, main Changed");
        // A row that differs, here in its last byte.
        assert_eq!(names(&old, &old.replace("\\07\" }>", "\\08\" }>")), "Cart Unchanged, Log Changed, main Unchanged");
    }

    #[test]
    fn names_and_order_of_internal_symbols_do_not_count() {
        let actors = [("Cart", "shared"), ("Log", "rt_print")];
        let old = program(&actors, SHARED);
        let new = format!("@text_0 = internal constant [1 x i8] c\"\\00\", align 1\n{}", old.replace("@text_0", "@text_1").replace("@shared", "@other"));
        assert_eq!(names(&old, &new), "Cart Unchanged, Log Unchanged, main Unchanged");
    }

    #[test]
    fn a_position_counts_only_when_it_means_another_type() {
        let (cart, log, more) = (("Cart", "rt_spawn"), ("Log", "rt_print"), ("More", "rt_print"));
        let old = program(&[cart, log], "");
        assert_eq!(names(&old, &program(&[cart, log, more], "")), "Cart Unchanged, Log Unchanged, More Added, main Unchanged");
        assert_eq!(names(&old, &program(&[cart, more, log], "")), "Cart Changed, More Added, Log Unchanged, main Unchanged");
        assert_eq!(names(&old, &program(&[cart], "")), "Cart Unchanged, Log Removed, main Unchanged");
        assert_eq!(names(&old, &program(&[log], "")), "Log Unchanged, Cart Removed, main Unchanged");
    }

    #[test]
    fn what_cannot_be_followed_is_never_unchanged() {
        let actors = [("Cart", "shared"), ("Log", "rt_print")];
        let old = program(&actors, SHARED);
        // A table that this version does not know may be about any actor.
        let table = |byte: u8| format!("{old}@atto_new_table_v1 = constant {}, align 8\n", bytes(&[byte; 4]));
        assert_eq!(names(&table(1), &table(2)), "Cart Changed, Log Changed, main Changed");
        for bad in [
            program(&actors, ""), // `shared` is missing
            format!("{old}@counter = internal global i64 0, align 8\n@x = global i64 0\n"),
            format!("{old}@shared = internal constant [1 x i8] c\"\\00\", align 8\n"),
            format!("{old}module asm \"nop\"\n"),
            old.replace("@shared(i64 %v0) {", "@\"shared\"(i64 %v0) {"),
            old.replace("_count_v1 = constant [8 x i8] c\"\\02", "_count_v1 = constant [8 x i8] c\"\\03"),
            old.replace("_count_v1 = constant [8 x i8] c\"\\02", "_count_v1 = constant [8 x i8] c\"\\00"),
            old.replace("oreslang_source_mail_actor_count_v1", "another_count"),
            program(&[("Cart", "shared"), ("Cart", "shared")], SHARED),
            old[..old.len() - 2].to_string(),
            String::new(),
        ] {
            assert!(compare(&old, &bad).is_err(), "{bad}");
            assert!(compare(&bad, &old).is_err(), "{bad}");
        }
    }
}
