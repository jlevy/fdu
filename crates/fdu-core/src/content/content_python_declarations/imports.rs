//! Typed witnesses for the private Python import-graph producer.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::dependencies::{dependency_bytes, validate_dependencies};

use super::{
    ClassBaseBinding, PythonClassBase, PythonDeclaration, PythonDeclarationKind, PythonDependency,
    PythonRefusal,
};

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub(crate) enum ImportBaseBinding {
    OutsideScope,
    OpaqueModuleBinding,
    MultipleWrites,
    NoPriorImport,
    Import {
        binding: Box<str>,
        member: Box<str>,
        module: Option<Box<str>>,
        level: u32,
        import_span: (u32, u32),
    },
}

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct PythonImportBase {
    pub class_start: u32,
    pub base_ordinal: u32,
    span: (u32, u32),
    #[serde(flatten)]
    pub binding: ImportBaseBinding,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(crate) struct PythonImportFacts {
    pub classes: Box<[(Box<str>, u32)]>,
    pub bases: Box<[PythonImportBase]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependencies: Option<Box<[PythonDependency]>>,
}

impl PythonImportFacts {
    pub(super) fn validate(
        &self,
        source: &str,
        declarations: &[PythonDeclaration],
        same_file_bases: &[PythonClassBase],
        limit: usize,
    ) -> Result<(), PythonRefusal> {
        if self.classes.len() > limit || self.bases.len() > limit {
            return Err(PythonRefusal::Declarations);
        }
        if self.bases.len() != same_file_bases.len()
            || self.classes.windows(2).any(|pair| pair[0].0 >= pair[1].0)
        {
            return Err(PythonRefusal::InvalidImportFacts);
        }
        let mut class_starts = BTreeSet::new();
        for (name, start) in &self.classes {
            let index = declarations
                .binary_search_by_key(start, |row| row.start)
                .map_err(|_| PythonRefusal::InvalidImportFacts)?;
            let row = &declarations[index];
            let written = source.get(row.name_start as usize..row.name_end as usize);
            if row.kind != PythonDeclarationKind::Class
                || row.owner.is_some()
                || !class_starts.insert(*start)
                || !python_name_component(name)
                || !written.is_some_and(|written| agrees_with_ascii_spelling(written, name))
            {
                return Err(PythonRefusal::InvalidImportFacts);
            }
        }
        if self
            .bases
            .iter()
            .zip(same_file_bases)
            .any(|(base, same_file)| !base.validate(source, same_file))
        {
            return Err(PythonRefusal::InvalidImportFacts);
        }
        if let Some(dependencies) = &self.dependencies {
            validate_dependencies(dependencies, declarations, source, limit)?;
        }
        Ok(())
    }

    pub(super) fn bytes(&self) -> Option<usize> {
        let class_rows = self.classes.len().checked_mul(std::mem::size_of::<(Box<str>, u32)>())?;
        let base_rows = self.bases.len().checked_mul(std::mem::size_of::<PythonImportBase>())?;
        let class_bytes = self
            .classes
            .iter()
            .try_fold(class_rows, |sum, (name, _)| sum.checked_add(name.len()))?;
        let import_bytes =
            self.bases.iter().try_fold(class_bytes.checked_add(base_rows)?, |sum, base| {
                if let ImportBaseBinding::Import { binding, member, module, .. } = &base.binding {
                    sum.checked_add(binding.len())?
                        .checked_add(member.len())?
                        .checked_add(module.as_deref().map_or(0, str::len))
                } else {
                    Some(sum)
                }
            })?;
        match &self.dependencies {
            Some(rows) => import_bytes.checked_add(dependency_bytes(rows)?),
            None => Some(import_bytes),
        }
    }
}

impl PythonImportBase {
    fn validate(&self, source: &str, same_file: &PythonClassBase) -> bool {
        if (self.class_start, self.base_ordinal, self.span)
            != (same_file.class_start, same_file.base_ordinal, same_file.span)
        {
            return false;
        }
        match (&self.binding, same_file.binding) {
            (ImportBaseBinding::OutsideScope, ClassBaseBinding::OutsideScope)
            | (ImportBaseBinding::OpaqueModuleBinding, ClassBaseBinding::OpaqueModuleBinding)
            | (ImportBaseBinding::MultipleWrites, ClassBaseBinding::MultipleWrites)
            | (
                ImportBaseBinding::NoPriorImport,
                ClassBaseBinding::NoPriorClass | ClassBaseBinding::AuthoredClass { .. },
            ) => true,
            (
                ImportBaseBinding::Import { binding, member, module, level, import_span },
                ClassBaseBinding::NoPriorClass,
            ) => {
                let (start, end) = *import_span;
                let written_base = source.get(self.span.0 as usize..self.span.1 as usize);
                start < end
                    && end <= self.class_start
                    && source.get(start as usize..end as usize).is_some()
                    && written_base.is_some_and(|name| agrees_with_ascii_spelling(name, binding))
                    && python_name_component(binding)
                    && python_name_component(member)
                    && module
                        .as_deref()
                        .map_or(*level != 0, |module| module.split('.').all(python_name_component))
            }
            _ => false,
        }
    }
}

pub(crate) fn python_name_component(name: &str) -> bool {
    // The native parser and independent oracle own Python's Unicode identifier
    // rules. Admission here rejects empty or path-like components structurally.
    let mut chars = name.chars();
    chars.next().is_some_and(|ch| ch == '_' || ch.is_ascii_alphabetic() || !ch.is_ascii())
        && chars.all(|ch| ch == '_' || ch.is_ascii_alphanumeric() || !ch.is_ascii())
        && !name.chars().any(|ch| ch.is_whitespace() || ch.is_control())
}

fn agrees_with_ascii_spelling(original: &str, normalized: &str) -> bool {
    // Python normalizes Unicode identifiers, which can change the byte spelling.
    !original.is_ascii() || original == normalized
}
