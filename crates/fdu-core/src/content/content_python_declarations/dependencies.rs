//! Verified written imports retained for a later module dependency pass.

use serde::{Deserialize, Serialize};

use super::{PythonDeclaration, PythonRefusal, python_name_component};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DependencyKind {
    Import,
    FromImport,
}

pub(crate) type DependencyAlias = (Box<str>, Option<Box<str>>, u32, u32);

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(crate) struct PythonDependency(
    pub DependencyKind,
    pub Option<Box<str>>,
    pub u32,
    pub Option<u32>,
    pub u32,
    pub u32,
    pub Box<[DependencyAlias]>,
);

fn dotted_name(name: &str) -> bool {
    name.split('.').all(python_name_component)
}

pub(super) fn validate_dependencies(
    dependencies: &[PythonDependency],
    declarations: &[PythonDeclaration],
    source: &str,
    limit: usize,
) -> Result<(), PythonRefusal> {
    let aliases = dependencies.iter().try_fold(0_usize, |sum, row| sum.checked_add(row.6.len()));
    if dependencies.len() > limit || aliases.is_none_or(|count| count > limit) {
        return Err(PythonRefusal::Declarations);
    }
    if dependencies.windows(2).any(|pair| pair[0].5 > pair[1].4)
        || dependencies.iter().any(|row| !row.valid(declarations, source))
    {
        return Err(PythonRefusal::InvalidImportFacts);
    }
    Ok(())
}

pub(super) fn dependency_bytes(dependencies: &[PythonDependency]) -> Option<usize> {
    let rows = dependencies.len().checked_mul(std::mem::size_of::<PythonDependency>())?;
    dependencies.iter().try_fold(rows, |sum, row| {
        let alias_rows = row.6.len().checked_mul(std::mem::size_of::<DependencyAlias>())?;
        let total =
            sum.checked_add(alias_rows)?.checked_add(row.1.as_deref().map_or(0, str::len))?;
        row.6.iter().try_fold(total, |sum, (name, alias, _, _)| {
            sum.checked_add(name.len())?.checked_add(alias.as_deref().map_or(0, str::len))
        })
    })
}

impl PythonDependency {
    fn valid(&self, declarations: &[PythonDeclaration], source: &str) -> bool {
        let Self(kind, module, level, parent, start, end, aliases) = self;
        let keyword = match kind {
            DependencyKind::Import if module.is_none() && *level == 0 => "import",
            DependencyKind::FromImport if module.as_deref().map_or(*level > 0, dotted_name) => {
                "from"
            }
            _ => return false,
        };
        let starts_with_keyword = source
            .get(*start as usize..*end as usize)
            .and_then(|text| text.strip_prefix(keyword))
            .and_then(|tail| tail.chars().next())
            .is_some_and(|character| {
                character == '\\'
                    || character.is_whitespace()
                    || (*kind == DependencyKind::FromImport && character == '.')
            });
        starts_with_keyword
            && parent.is_none_or(|anchor| {
                declarations.binary_search_by_key(&anchor, |row| row.start).ok().is_some_and(
                    |index| {
                        let owner = &declarations[index];
                        owner.header_end <= *start && *end <= owner.end
                    },
                )
            })
            && !aliases.is_empty()
            && aliases.windows(2).all(|pair| pair[0].3 <= pair[1].2)
            && aliases.iter().all(|(name, alias, begin, finish)| {
                *start < *begin
                    && begin < finish
                    && finish <= end
                    && source.get(*begin as usize..*finish as usize).is_some()
                    && alias.as_deref().is_none_or(python_name_component)
                    && match kind {
                        DependencyKind::Import => dotted_name(name),
                        DependencyKind::FromImport => {
                            python_name_component(name)
                                || (name.as_ref() == "*" && aliases.len() == 1 && alias.is_none())
                        }
                    }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_dependency_facts_keep_aliases_and_refuse_invalid_spans() {
        let source = "from.pkg import A as B\n";
        let row = |alias_start, alias_end| {
            PythonDependency(
                DependencyKind::FromImport,
                Some("pkg".into()),
                1,
                None,
                0,
                22,
                Box::new([("A".into(), Some("B".into()), alias_start, alias_end)]),
            )
        };
        assert_eq!(validate_dependencies(&[row(16, 22)], &[], source, 1), Ok(()));
        assert_eq!(
            validate_dependencies(&[row(16, 22)], &[], source, 0),
            Err(PythonRefusal::Declarations)
        );
        assert_eq!(
            validate_dependencies(&[row(16, 25)], &[], source, 1),
            Err(PythonRefusal::InvalidImportFacts)
        );
        assert_eq!(
            dependency_bytes(&[row(16, 22)]),
            Some(
                std::mem::size_of::<PythonDependency>()
                    + std::mem::size_of::<DependencyAlias>()
                    + 5
            )
        );
    }
}
