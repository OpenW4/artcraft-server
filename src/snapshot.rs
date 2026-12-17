use crate::jobs::Operation;
use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, File},
    io::{self, Read},
    path::Path,
};

pub(crate) struct Budget {
    bytes: u64,
    entries: usize,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            bytes: 1024 * 1024 * 1024,
            entries: 10_000,
        }
    }
}

pub(crate) fn copy_input(
    input: &Path,
    target: &Path,
    operation: Operation,
    budget: &mut Budget,
) -> Result<()> {
    ensure!(
        input.is_absolute(),
        "se requiere una ruta de entrada absoluta"
    );
    reject_link(input)?;
    let origin = fs::canonicalize(input).context("entrada inaccesible")?;
    if matches!(operation, Operation::NoteTree) {
        ensure!(
            origin.is_dir(),
            "NoteCraft requiere un directorio de cuadernos"
        );
        let parent = target.parent().context("directorio de trabajo inválido")?;
        ensure!(
            !parent.starts_with(&origin),
            "la entrada contiene el directorio de trabajo"
        );
        copy_tree(&origin, target, budget, 0)?;
    } else {
        let extension = Path::new(operation.input_name()).extension();
        ensure!(
            origin
                .extension()
                .zip(extension)
                .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b)),
            "extensión de entrada incompatible con la operación"
        );
        copy_file(&origin, target, budget)?;
    }
    Ok(())
}

fn reject_link(path: &Path) -> Result<fs::Metadata> {
    let metadata = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(
            metadata.file_attributes() & 0x400 == 0,
            "la entrada contiene un punto de reanálisis"
        );
    }
    ensure!(
        !metadata.is_symlink(),
        "la entrada contiene un enlace simbólico"
    );
    Ok(metadata)
}

fn copy_file(source: &Path, target: &Path, budget: &mut Budget) -> Result<()> {
    let metadata = reject_link(source)?;
    ensure!(metadata.is_file(), "la entrada debe ser un archivo regular");
    ensure!(
        metadata.len() <= budget.bytes,
        "límite de tamaño de entrada excedido"
    );
    let mut output = File::create(target)?;
    let count = io::copy(&mut File::open(source)?.take(budget.bytes + 1), &mut output)?;
    ensure!(
        count <= budget.bytes,
        "límite de tamaño de entrada excedido"
    );
    budget.bytes -= count;
    output.sync_all()?;
    Ok(())
}

fn copy_tree(source: &Path, target: &Path, budget: &mut Budget, depth: usize) -> Result<()> {
    ensure!(depth <= 32, "profundidad máxima de cuadernos excedida");
    fs::create_dir(target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        ensure!(
            budget.entries > 0,
            "límite de archivos y directorios excedido"
        );
        budget.entries -= 1;
        let input = entry.path();
        let output = target.join(entry.file_name());
        if reject_link(&input)?.is_dir() {
            copy_tree(&input, &output, budget, depth + 1)?;
        } else {
            copy_file(&input, &output, budget)?;
        }
    }
    Ok(())
}
