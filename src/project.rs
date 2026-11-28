use crate::metrics::{self, FileMetrics};
use cargo_metadata::MetadataCommand;
use std::collections::{BTreeMap, HashSet};
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub struct Project {
    pub root: PathBuf,
    members: HashSet<PathBuf>,
    target_dir: PathBuf,
    targets: Vec<Module>,
}

// A file can be used by multiple targets, or even both as a crate root and
// as an ordinary `mod name;`. Those uses need not resolve its children alike.
#[derive(Clone, Eq, Hash, PartialEq)]
struct Module {
    file: PathBuf,
    nested_dir: bool,
    test: bool,
}

impl Project {
    pub fn discover() -> Result<Self> {
        Self::discover_from(&std::env::current_dir()?)
    }

    fn discover_from(cwd: &Path) -> Result<Self> {
        let metadata = MetadataCommand::new().current_dir(cwd).no_deps().exec()?;
        let root = metadata.workspace_root.as_std_path().canonicalize()?;
        let target_dir = metadata.target_directory.as_std_path();
        let target_dir = target_dir
            .canonicalize()
            .unwrap_or_else(|_| target_dir.to_owned());
        let mut members = HashSet::new();
        let mut targets = Vec::new();
        for package in metadata.workspace_packages() {
            members.insert(
                package
                    .manifest_path
                    .as_std_path()
                    .parent()
                    .unwrap()
                    .canonicalize()?,
            );
            for target in &package.targets {
                targets.push(Module {
                    file: target.src_path.as_std_path().canonicalize()?,
                    nested_dir: false,
                    test: target.is_test(),
                });
            }
        }
        Ok(Self {
            root,
            members,
            target_dir,
            targets,
        })
    }

    pub fn analyze(
        &self,
        scope: Option<&Path>,
        count_try_operator: bool,
    ) -> Result<Vec<FileMetrics>> {
        let scope = scope.map(fs::canonicalize).transpose()?;
        let scope = scope.as_deref();
        if let Some(scope) = scope
            && !scope.starts_with(&self.root)
        {
            return Err(format!("{} is outside the workspace", scope.display()).into());
        }
        let selected = |path: &Path| scope.is_none_or(|s| path.starts_with(s));
        let mut records = BTreeMap::new();
        let mut visited = HashSet::new();
        let mut pending = self.targets.clone();
        while let Some(module) = pending.pop() {
            if !visited.insert(module.clone()) || !self.allowed(&module.file) {
                continue;
            }
            let source = read_source(&module.file)?;
            let in_scope = selected(&module.file);
            // A cheap negative check: without the literal keyword there is
            // no module declaration to follow. False positives only cost a parse.
            if !in_scope && !source.contains("mod") {
                continue;
            }
            let ast = parse(&module.file, &source)?;
            let test = module.test || metrics::cfg_test(&ast.attrs);
            let parent = module.file.parent().unwrap();
            let children = if module.nested_dir {
                parent.join(module.file.file_stem().unwrap())
            } else {
                parent.to_owned()
            };
            collect_modules(&ast.items, &children, parent, test, &mut pending)?;
            if in_scope {
                let path = self.relative(&module.file)?;
                // Only exclusively test-reachable files are wholly test code.
                if !test || !records.contains_key(&path) {
                    records.insert(
                        path.clone(),
                        metrics::measure(path, &source, &ast, test, count_try_operator),
                    );
                }
            }
        }

        self.visit_loose_sources(scope, |path| {
            let name = self.relative(path)?;
            if let std::collections::btree_map::Entry::Vacant(entry) = records.entry(name.clone()) {
                let source = read_source(path)?;
                let ast = parse(path, &source)?;
                let test = metrics::cfg_test(&ast.attrs);
                entry.insert(metrics::measure(
                    name,
                    &source,
                    &ast,
                    test,
                    count_try_operator,
                ));
            }
            Ok(())
        })?;
        if let Some(file) = scope
            && file.is_file()
            && records.is_empty()
        {
            return Err(format!("{} is not a project Rust source", file.display()).into());
        }
        Ok(records.into_values().collect())
    }

    // Cargo doesn't list unlinked sources. Walk only the intersection of
    // member trees and the requested scope; don't parse unrelated loose files.
    fn visit_loose_sources(
        &self,
        scope: Option<&Path>,
        mut visit: impl FnMut(&Path) -> Result<()>,
    ) -> Result<()> {
        let mut dirs_seen = HashSet::new();
        for member in &self.members {
            let start = match scope {
                Some(s) if s.starts_with(member) => s,
                Some(s) if !member.starts_with(s) => continue,
                _ => member,
            };
            if !self.allowed(start) {
                continue;
            }
            let mut paths = vec![start.to_owned()];
            while let Some(path) = paths.pop() {
                if path.is_dir() {
                    if !dirs_seen.insert(path.clone()) {
                        continue;
                    }
                    for entry in fs::read_dir(path)? {
                        let entry = entry?;
                        let kind = entry.file_type()?;
                        let child = entry.path();
                        if kind.is_dir() && !self.skip_dir(&child)
                            || kind.is_file() && is_rs(&child)
                        {
                            paths.push(child);
                        }
                    }
                } else if is_rs(&path) && path.is_file() {
                    visit(&path)?;
                }
            }
        }
        Ok(())
    }

    fn relative(&self, path: &Path) -> Result<String> {
        let relative = path
            .strip_prefix(&self.root)?
            .to_str()
            .ok_or_else(|| format!("non-UTF-8 source path: {}", path.display()))?;
        Ok(relative.replace(std::path::MAIN_SEPARATOR, "/"))
    }

    fn skip_dir(&self, dir: &Path) -> bool {
        self.artifact_dir(dir) || (!self.members.contains(dir) && dir.join("Cargo.toml").is_file())
    }

    fn artifact_dir(&self, dir: &Path) -> bool {
        dir == self.target_dir
            || matches!(
                dir.file_name().and_then(|n| n.to_str()),
                Some(".git" | ".hg" | ".svn")
            )
            || (dir.ends_with("target")
                && dir
                    .parent()
                    .is_some_and(|p| p == self.root || self.members.contains(p)))
            || dir.join("CACHEDIR.TAG").is_file()
    }

    fn allowed(&self, path: &Path) -> bool {
        if !path.starts_with(&self.root) {
            return false;
        }
        let mut dirs = path
            .ancestors()
            .skip(usize::from(!path.is_dir()))
            .take_while(|p| *p != self.root);
        !dirs.clone().any(|dir| self.artifact_dir(dir))
            && dirs
                .find(|dir| dir.join("Cargo.toml").is_file())
                .is_none_or(|dir| self.members.contains(dir))
    }
}

fn is_rs(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "rs")
}

fn read_source(file: &Path) -> Result<String> {
    fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()).into())
}

fn parse(file: &Path, source: &str) -> Result<syn::File> {
    syn::parse_file(source).map_err(|e| format!("{}: {e}", file.display()).into())
}

fn path_attr(attrs: &[syn::Attribute]) -> Option<PathBuf> {
    attrs.iter().find_map(|attr| {
        if attr.path().is_ident("path")
            && let syn::Meta::NameValue(value) = &attr.meta
            && let syn::Expr::Lit(expr) = &value.value
            && let syn::Lit::Str(path) = &expr.lit
        {
            Some(PathBuf::from(path.value()))
        } else {
            None
        }
    })
}

// In a non-mod.rs file, `mod child;` starts in the logical module's
// directory, but a top-level #[path] starts beside the containing file.
// Entering an inline module makes both lookups relative to its directory.
fn collect_modules(
    items: &[syn::Item],
    children: &Path,
    attr_base: &Path,
    inherited: bool,
    pending: &mut Vec<Module>,
) -> Result<()> {
    for item in items {
        let syn::Item::Mod(module) = item else {
            continue;
        };
        let test = inherited || metrics::cfg_test(&module.attrs);
        let ident = module.ident.to_string();
        let name = ident.trim_start_matches("r#");
        let explicit = path_attr(&module.attrs).map(|p| attr_base.join(p));
        if let Some((_, items)) = &module.content {
            let dir = explicit.unwrap_or_else(|| children.join(name));
            collect_modules(items, &dir, &dir, test, pending)?;
        } else {
            let (path, nested_dir) = if let Some(path) = explicit {
                (path, false)
            } else {
                let flat = children.join(format!("{name}.rs"));
                if flat.is_file() {
                    (flat, true)
                } else {
                    (children.join(name).join("mod.rs"), false)
                }
            };
            // A cfg-gated module needn't exist on this checkout/platform.
            if path.is_file() {
                pending.push(Module {
                    file: path.canonicalize()?,
                    nested_dir,
                    test,
                });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
