//! Culebra: un lenguaje de programación en español que compila a Rust.
//!
//! La tubería es: texto → [`lexico`] → [`sintactico`] → [`semantico`] (produce el [`ir`])
//! → [`generador`] → Rust. El mismo IR también se traduce a Python con [`python`].

pub mod ast;
pub mod error;
pub mod formateador;
pub mod generador;
pub mod ir;
pub mod lexico;
pub mod paralelo;
pub mod propiedad;
pub mod python;
pub mod semantico;
pub mod sintactico;
pub mod sugerencias;

use error::Error;

/// Traduce el código de un archivo `.clb` a código Rust. `archivo` solo se usa para los
/// comentarios del código generado.
pub fn compilar_a_rust(fuente: &str, archivo: &str) -> Result<String, Error> {
    Ok(compilar(fuente, archivo)?.rust)
}

/// El resultado de compilar: el código Rust y los crates que necesita.
pub struct Compilado {
    pub rust: String,
    /// Si no está vacío, el programa se construye con cargo en lugar de rustc.
    pub crates: Vec<ir::Crate>,
}

/// Compila un archivo como extensión de Python: el Rust usa PyO3, y los avisos dicen qué
/// funciones no se exportan porque sus tipos no cruzan la frontera.
pub fn compilar_para_python(
    fuente: &str,
    archivo: &str,
    modulo: &str,
) -> Result<(Compilado, Vec<String>), Error> {
    let fuente = normalizar(fuente);
    let tokens = lexico::analizar(&fuente)?;
    let programa = sintactico::analizar(&tokens)?;
    let mut revisado = semantico::revisar_modulo(&programa)?;
    propiedad::prestar_parametros(&mut revisado);
    propiedad::mover_ultimos_usos(&mut revisado);
    let (rust, avisos) = generador::generar_modulo(&revisado, archivo, modulo);
    Ok((
        Compilado {
            rust,
            crates: revisado.crates.clone(),
        },
        avisos,
    ))
}

pub fn compilar(fuente: &str, archivo: &str) -> Result<Compilado, Error> {
    let fuente = normalizar(fuente);
    let tokens = lexico::analizar(&fuente)?;
    let programa = sintactico::analizar(&tokens)?;
    let mut revisado = semantico::revisar(&programa)?;
    propiedad::prestar_parametros(&mut revisado);
    propiedad::mover_ultimos_usos(&mut revisado);
    Ok(Compilado {
        rust: generador::generar(&revisado, archivo),
        crates: revisado.crates.clone(),
    })
}

/// Cuántas lecturas de valores compartidos tiene el programa y cuántas se mueven en lugar
/// de contarse.
pub fn estadisticas(fuente: &str) -> Result<propiedad::Estadisticas, Error> {
    let fuente = normalizar(fuente);
    let tokens = lexico::analizar(&fuente)?;
    let programa = sintactico::analizar(&tokens)?;
    let mut revisado = semantico::revisar(&programa)?;
    propiedad::prestar_parametros(&mut revisado);
    propiedad::mover_ultimos_usos(&mut revisado);
    Ok(propiedad::estadisticas(&revisado))
}

/// Cada ciclo del programa, con su función, su línea y si se reparte entre núcleos o por qué
/// no. Es lo que muestra `culebra explicar`.
pub fn explicar_paralelismo(fuente: &str) -> Result<Vec<paralelo::Explicacion>, Error> {
    let fuente = normalizar(fuente);
    let tokens = lexico::analizar(&fuente)?;
    let programa = sintactico::analizar(&tokens)?;
    let mut revisado = semantico::revisar(&programa)?;
    propiedad::prestar_parametros(&mut revisado);
    propiedad::mover_ultimos_usos(&mut revisado);
    Ok(paralelo::explicar(&revisado))
}

/// Traduce el código de un archivo `.clb` a Python, con la misma salida que el programa
/// compilado.
pub fn traducir_a_python(fuente: &str, archivo: &str) -> Result<String, Error> {
    let fuente = normalizar(fuente);
    let tokens = lexico::analizar(&fuente)?;
    let programa = sintactico::analizar(&tokens)?;
    let revisado = semantico::revisar(&programa)?;
    if let Some(usado) = revisado.crates.first() {
        return Err(Error::nuevo(
            format!(
                "el programa usa el crate de Rust {}, que no existe en Python",
                usado.nombre
            ),
            usado.posicion,
        )
        .con_ayuda("un programa con crates de Rust solo se puede compilar, no traducir"));
    }
    Ok(python::traducir(&revisado, archivo))
}

/// Une las letras escritas con un acento combinado (por ejemplo una `o` seguida del acento
/// U+0301, como guardan los textos algunos sistemas) en la letra acentuada de un solo
/// carácter. Sin esto, `función` escrita así no se reconocería como palabra clave.
///
/// Cubre las letras del español: vocales con acento, `ñ` y `ü`.
pub fn normalizar(fuente: &str) -> String {
    let mut resultado = String::with_capacity(fuente.len());
    let mut caracteres = fuente.chars().peekable();
    while let Some(c) = caracteres.next() {
        let compuesta = caracteres.peek().and_then(|&marca| componer(c, marca));
        match compuesta {
            Some(letra) => {
                resultado.push(letra);
                caracteres.next();
            }
            None => resultado.push(c),
        }
    }
    resultado
}

fn componer(base: char, marca: char) -> Option<char> {
    const AGUDO: char = '\u{301}';
    const TILDE: char = '\u{303}';
    const DIERESIS: char = '\u{308}';
    Some(match (base, marca) {
        ('a', AGUDO) => 'á',
        ('e', AGUDO) => 'é',
        ('i', AGUDO) => 'í',
        ('o', AGUDO) => 'ó',
        ('u', AGUDO) => 'ú',
        ('A', AGUDO) => 'Á',
        ('E', AGUDO) => 'É',
        ('I', AGUDO) => 'Í',
        ('O', AGUDO) => 'Ó',
        ('U', AGUDO) => 'Ú',
        ('n', TILDE) => 'ñ',
        ('N', TILDE) => 'Ñ',
        ('u', DIERESIS) => 'ü',
        ('U', DIERESIS) => 'Ü',
        _ => return None,
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn acentos_combinados_se_vuelven_un_caracter() {
        assert_eq!(
            normalizar("funcio\u{301}n an\u{303}o pingu\u{308}ino"),
            "función año pingüino"
        );
    }

    #[test]
    fn la_palabra_clave_con_acento_combinado_funciona() {
        let fuente = "funcio\u{301}n principal():\n    imprimir(\"hola\")\n";
        assert!(compilar_a_rust(fuente, "prueba.clb").is_ok());
    }

    #[test]
    fn saltos_de_linea_de_windows() {
        let unix = "función principal():\n    x = 1\n    imprimir(x)\n";
        let windows = unix.replace('\n', "\r\n");
        assert_eq!(
            compilar_a_rust(&windows, "a.clb"),
            compilar_a_rust(unix, "a.clb")
        );
    }
}
