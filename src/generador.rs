//! Genera el código Rust equivalente a un programa ya revisado.
//!
//! - Cada función de Culebra se vuelve una función de Rust con el prefijo `cul_`, y las
//!   funciones de apoyo usan el prefijo `culebra_`, para que ningún nombre del usuario
//!   choque con Rust ni con el código de apoyo.
//! - En esta fase todo `Texto` es un `Rc<str>`: se comparte contando referencias. El
//!   análisis de propiedad de la fase 4 reemplazará esos conteos por movimientos y préstamos.
//! - Las operaciones con `Entero` revisan desbordes y divisiones entre cero, y fallan con
//!   un mensaje en español en lugar del pánico en inglés de Rust.
//! - Antes de cada sentencia va un comentario con su línea en el archivo `.clb`.

use std::fmt::Write;

use crate::ast::{OperadorBinario, OperadorUnario};
use crate::ir::{
    Expresion, FormaExpresion, FormaSentencia, Funcion, Parte, Programa, Sentencia, Tipo,
};

const APOYO: &str = r#"use std::rc::Rc;

fn culebra_falla(mensaje: &str) -> ! {
    panic!("{}", mensaje)
}

fn culebra_sumar(a: i64, b: i64) -> i64 {
    a.checked_add(b).unwrap_or_else(|| culebra_falla("una suma dio un resultado que no cabe en un Entero"))
}

fn culebra_restar(a: i64, b: i64) -> i64 {
    a.checked_sub(b).unwrap_or_else(|| culebra_falla("una resta dio un resultado que no cabe en un Entero"))
}

fn culebra_multiplicar(a: i64, b: i64) -> i64 {
    a.checked_mul(b).unwrap_or_else(|| culebra_falla("una multiplicación dio un resultado que no cabe en un Entero"))
}

fn culebra_negar(a: i64) -> i64 {
    a.checked_neg().unwrap_or_else(|| culebra_falla("cambiar el signo dio un resultado que no cabe en un Entero"))
}

/// División entera hacia abajo, como `//` en Python: -7 // 2 da -4.
fn culebra_dividir_entero(a: i64, b: i64) -> i64 {
    if b == 0 {
        culebra_falla("división entre cero");
    }
    let cociente = a.checked_div(b).unwrap_or_else(|| culebra_falla("una división dio un resultado que no cabe en un Entero"));
    if a % b != 0 && ((a < 0) != (b < 0)) { cociente - 1 } else { cociente }
}

/// Residuo con el signo del divisor, como `%` en Python: -7 % 2 da 1.
fn culebra_residuo(a: i64, b: i64) -> i64 {
    if b == 0 {
        culebra_falla("división entre cero");
    }
    let residuo = a.wrapping_rem(b);
    if residuo != 0 && ((residuo < 0) != (b < 0)) { residuo + b } else { residuo }
}

fn culebra_dividir(a: f64, b: f64) -> f64 {
    if b == 0.0 {
        culebra_falla("división entre cero");
    }
    a / b
}

fn culebra_dividir_piso(a: f64, b: f64) -> f64 {
    if b == 0.0 {
        culebra_falla("división entre cero");
    }
    (a / b).floor()
}

fn culebra_residuo_decimal(a: f64, b: f64) -> f64 {
    if b == 0.0 {
        culebra_falla("división entre cero");
    }
    let residuo = a % b;
    if residuo != 0.0 && ((residuo < 0.0) != (b < 0.0)) { residuo + b } else { residuo }
}

fn culebra_a_entero(x: f64) -> i64 {
    if !x.is_finite() || x >= 9223372036854775808.0 || x < -9223372036854775808.0 {
        culebra_falla("este Decimal no cabe en un Entero");
    }
    x.trunc() as i64
}

/// Muestra un Decimal igual que `repr` en Python: los dígitos más cortos que reproducen
/// el número, en notación normal si el exponente está entre -4 y 15 ("3.0", "0.0001") y
/// en notación científica fuera de ese rango ("1e+16", "1e-05").
fn culebra_decimal_a_texto(x: f64) -> String {
    if x.is_nan() {
        return "nan".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf".to_string() } else { "-inf".to_string() };
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0.0".to_string() } else { "0.0".to_string() };
    }
    // `{:e}` da los dígitos más cortos que reproducen el número, como Python.
    let cientifico = format!("{x:e}");
    let (mantisa, exponente) = cientifico.split_once('e').unwrap_or((&cientifico, "0"));
    let exponente: i32 = exponente.parse().unwrap_or(0);
    let signo = if x < 0.0 { "-" } else { "" };
    let digitos: String = mantisa.chars().filter(char::is_ascii_digit).collect();
    if (-4..16).contains(&exponente) {
        let enteros = exponente + 1;
        let cantidad = digitos.len() as i32;
        let cuerpo = if enteros <= 0 {
            format!("0.{}{digitos}", "0".repeat((-enteros) as usize))
        } else if enteros >= cantidad {
            format!("{digitos}{}.0", "0".repeat((enteros - cantidad) as usize))
        } else {
            let (izquierda, derecha) = digitos.split_at(enteros as usize);
            format!("{izquierda}.{derecha}")
        };
        format!("{signo}{cuerpo}")
    } else {
        let (primero, resto) = digitos.split_at(1);
        let mantisa = if resto.is_empty() { primero.to_string() } else { format!("{primero}.{resto}") };
        let signo_exponente = if exponente < 0 { '-' } else { '+' };
        format!("{signo}{mantisa}e{signo_exponente}{:02}", exponente.abs())
    }
}

fn culebra_booleano_a_texto(b: bool) -> &'static str {
    if b { "verdadero" } else { "falso" }
}

fn culebra_unir(a: &str, b: &str) -> Rc<str> {
    let mut unido = String::with_capacity(a.len() + b.len());
    unido.push_str(a);
    unido.push_str(b);
    Rc::from(unido)
}
"#;

const PRINCIPAL: &str = r#"fn main() {
    std::panic::set_hook(Box::new(|informacion| {
        let mensaje = informacion
            .payload()
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| informacion.payload().downcast_ref::<&str>().copied())
            .unwrap_or("error desconocido");
        eprintln!("error al ejecutar el programa: {mensaje}");
    }));
    cul_principal();
}
"#;

pub fn generar(programa: &Programa, archivo: &str) -> String {
    let mut generador = Generador {
        rust: String::new(),
        archivo: archivo.to_string(),
        contador: 0,
    };
    let _ = writeln!(
        generador.rust,
        "// Generado por Culebra {} a partir de {archivo}. No lo edites a mano.",
        env!("CARGO_PKG_VERSION")
    );
    generador.rust.push_str(
        "#![allow(non_snake_case, dead_code, unused_mut, unused_variables, unused_parens, \
         unused_assignments, unreachable_code, while_true, uncommon_codepoints)]\n\n",
    );
    generador.rust.push_str(APOYO);
    for funcion in &programa.funciones {
        generador.rust.push('\n');
        generador.funcion(funcion);
    }
    generador.rust.push('\n');
    generador.rust.push_str(PRINCIPAL);
    generador.rust
}

struct Generador {
    rust: String,
    archivo: String,
    /// Para dar nombres únicos a las variables auxiliares de los `para` con paso.
    contador: usize,
}

impl Generador {
    fn funcion(&mut self, funcion: &Funcion) {
        let parametros: Vec<String> = funcion
            .parametros
            .iter()
            .map(|(nombre, tipo)| format!("mut {}: {}", variable(nombre), tipo_rust(*tipo)))
            .collect();
        let retorno = match funcion.retorno {
            Tipo::Nada => String::new(),
            tipo => format!(" -> {}", tipo_rust(tipo)),
        };
        let _ = writeln!(
            self.rust,
            "fn cul_{}({}){retorno} {{",
            funcion.nombre,
            parametros.join(", ")
        );
        self.bloque(&funcion.cuerpo, 1);
        self.rust.push_str("}\n");
    }

    fn bloque(&mut self, sentencias: &[Sentencia], nivel: usize) {
        for sentencia in sentencias {
            self.sentencia(sentencia, nivel);
        }
    }

    fn linea(&mut self, nivel: usize, texto: &str) {
        let _ = writeln!(self.rust, "{}{texto}", "    ".repeat(nivel));
    }

    fn sentencia(&mut self, sentencia: &Sentencia, nivel: usize) {
        let comentario = format!("// {}:{}", self.archivo, sentencia.linea);
        self.linea(nivel, &comentario);
        match &sentencia.forma {
            FormaSentencia::Expresion(expresion) => {
                let texto = format!("{};", expresion_rust(expresion));
                self.linea(nivel, &texto);
            }
            FormaSentencia::Declarar {
                nombre,
                tipo,
                valor,
            } => {
                let texto = format!(
                    "let mut {}: {} = {};",
                    variable(nombre),
                    tipo_rust(*tipo),
                    expresion_rust(valor)
                );
                self.linea(nivel, &texto);
            }
            FormaSentencia::Asignar { nombre, valor } => {
                let texto = format!("{} = {};", variable(nombre), expresion_rust(valor));
                self.linea(nivel, &texto);
            }
            FormaSentencia::Si { ramas, sino } => {
                for (indice, (condicion, cuerpo)) in ramas.iter().enumerate() {
                    let entrada = if indice == 0 { "if" } else { "} else if" };
                    let texto = format!("{entrada} {} {{", expresion_rust(condicion));
                    self.linea(nivel, &texto);
                    self.bloque(cuerpo, nivel + 1);
                }
                if let Some(cuerpo) = sino {
                    self.linea(nivel, "} else {");
                    self.bloque(cuerpo, nivel + 1);
                }
                self.linea(nivel, "}");
            }
            FormaSentencia::Mientras { condicion, cuerpo } => {
                let texto = format!("while {} {{", expresion_rust(condicion));
                self.linea(nivel, &texto);
                self.bloque(cuerpo, nivel + 1);
                self.linea(nivel, "}");
            }
            FormaSentencia::Para {
                variable: nombre,
                inicio,
                fin,
                paso,
                cuerpo,
            } => {
                self.para(&variable(nombre), inicio, fin, paso.as_ref(), cuerpo, nivel);
            }
            FormaSentencia::Regresa(Some(valor)) => {
                let texto = format!("return {};", expresion_rust(valor));
                self.linea(nivel, &texto);
            }
            FormaSentencia::Regresa(None) => self.linea(nivel, "return;"),
            FormaSentencia::Romper => self.linea(nivel, "break;"),
            FormaSentencia::Continuar => self.linea(nivel, "continue;"),
        }
    }

    /// `rango(inicio, fin)` se vuelve un rango de Rust. Con paso hace falta un ciclo propio,
    /// porque el paso puede ser negativo y se conoce hasta que el programa corre.
    fn para(
        &mut self,
        nombre: &str,
        inicio: &Expresion,
        fin: &Expresion,
        paso: Option<&Expresion>,
        cuerpo: &[Sentencia],
        nivel: usize,
    ) {
        let Some(paso) = paso else {
            let texto = format!(
                "for mut {nombre} in {}..{} {{",
                expresion_rust(inicio),
                expresion_rust(fin)
            );
            self.linea(nivel, &texto);
            self.bloque(cuerpo, nivel + 1);
            self.linea(nivel, "}");
            return;
        };

        let n = self.contador;
        self.contador += 1;
        let (paso_v, fin_v, siguiente_v) = (
            format!("culebra_paso_{n}"),
            format!("culebra_fin_{n}"),
            format!("culebra_siguiente_{n}"),
        );
        let dentro = nivel + 1;
        self.linea(nivel, "{");
        self.linea(
            dentro,
            &format!("let {paso_v}: i64 = {};", expresion_rust(paso)),
        );
        self.linea(
            dentro,
            &format!("let {fin_v}: i64 = {};", expresion_rust(fin)),
        );
        self.linea(dentro, &format!("if {paso_v} == 0 {{"));
        self.linea(
            dentro + 1,
            "culebra_falla(\"el paso de rango no puede ser cero\");",
        );
        self.linea(dentro, "}");
        self.linea(
            dentro,
            &format!("let mut {siguiente_v}: i64 = {};", expresion_rust(inicio)),
        );
        self.linea(
            dentro,
            &format!(
                "while ({paso_v} > 0 && {siguiente_v} < {fin_v}) || ({paso_v} < 0 && {siguiente_v} > {fin_v}) {{"
            ),
        );
        self.linea(
            dentro + 1,
            &format!("let mut {nombre}: i64 = {siguiente_v};"),
        );
        // Avanza antes del cuerpo para que `continuar` no se salte el incremento.
        self.linea(
            dentro + 1,
            &format!("{siguiente_v} = {siguiente_v}.checked_add({paso_v}).unwrap_or({fin_v});"),
        );
        self.bloque(cuerpo, dentro + 1);
        self.linea(dentro, "}");
        self.linea(nivel, "}");
    }
}

fn tipo_rust(tipo: Tipo) -> &'static str {
    match tipo {
        Tipo::Entero => "i64",
        Tipo::Decimal => "f64",
        Tipo::Texto => "Rc<str>",
        Tipo::Booleano => "bool",
        Tipo::Nada => "()",
    }
}

/// El nombre en Rust de una variable de Culebra. Los nombres que Rust reserva, y los que
/// empiezan como el código generado, llevan un prefijo para no chocar. Los que ya empiezan
/// con el prefijo también lo llevan, para que `match` y `v_match` no terminen siendo lo mismo.
fn variable(nombre: &str) -> String {
    const RESERVADAS: &[&str] = &[
        "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
        "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
        "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait",
        "true", "type", "unsafe", "use", "where", "while", "abstract", "become", "box", "do",
        "final", "macro", "override", "priv", "typeof", "unsized", "virtual", "yield", "try",
        "gen", "main", "_",
    ];
    if RESERVADAS.contains(&nombre)
        || nombre.starts_with("cul_")
        || nombre.starts_with("culebra_")
        || nombre.starts_with("v_")
        || nombre == "Rc"
    {
        format!("v_{nombre}")
    } else {
        nombre.to_string()
    }
}

fn expresion_rust(expresion: &Expresion) -> String {
    match &expresion.forma {
        FormaExpresion::Entero(valor) => format!("{valor}_i64"),
        // Un literal como 1e400 se lee como infinito, que en Rust no tiene sufijo `_f64`.
        FormaExpresion::Decimal(valor) if valor.is_infinite() => "f64::INFINITY".to_string(),
        FormaExpresion::Decimal(valor) => format!("{valor:?}_f64"),
        FormaExpresion::Booleano(valor) => valor.to_string(),
        FormaExpresion::Texto(partes) => texto_rust(partes),
        FormaExpresion::Variable(nombre) if expresion.tipo == Tipo::Texto => {
            format!("{}.clone()", variable(nombre))
        }
        FormaExpresion::Variable(nombre) => variable(nombre),
        FormaExpresion::Llamada { nombre, argumentos } => {
            let argumentos: Vec<String> = argumentos.iter().map(expresion_rust).collect();
            format!("cul_{nombre}({})", argumentos.join(", "))
        }
        FormaExpresion::Imprimir(argumentos) => {
            if argumentos.is_empty() {
                return "println!()".to_string();
            }
            let formato = vec!["{}"; argumentos.len()].join(" ");
            let valores: Vec<String> = argumentos.iter().map(mostrable).collect();
            format!("println!(\"{formato}\", {})", valores.join(", "))
        }
        FormaExpresion::ATexto(valor) => match valor.tipo {
            Tipo::Texto => expresion_rust(valor),
            Tipo::Entero => format!("Rc::<str>::from(({}).to_string())", expresion_rust(valor)),
            _ => format!("Rc::<str>::from({})", mostrable(valor)),
        },
        FormaExpresion::AEntero(valor) => format!("culebra_a_entero({})", expresion_rust(valor)),
        FormaExpresion::ADecimal(valor) => format!("(({}) as f64)", expresion_rust(valor)),
        FormaExpresion::Longitud(valor) => {
            format!("(({}).chars().count() as i64)", expresion_rust(valor))
        }
        FormaExpresion::Unaria { operador, operando } => {
            let operando_rust = expresion_rust(operando);
            match (operador, operando.tipo) {
                (OperadorUnario::Negativo, Tipo::Entero) => {
                    format!("culebra_negar({operando_rust})")
                }
                (OperadorUnario::Negativo, _) => format!("(-{operando_rust})"),
                (OperadorUnario::No, _) => format!("(!{operando_rust})"),
            }
        }
        FormaExpresion::Binaria {
            operador,
            izquierda,
            derecha,
        } => binaria_rust(*operador, izquierda, derecha),
    }
}

fn binaria_rust(operador: OperadorBinario, izquierda: &Expresion, derecha: &Expresion) -> String {
    use OperadorBinario as O;
    let a = expresion_rust(izquierda);
    let b = expresion_rust(derecha);
    // Después de la revisión de tipos, los dos lados tienen el mismo tipo.
    match (operador, izquierda.tipo) {
        (O::Suma, Tipo::Texto) => format!("culebra_unir(&{a}, &{b})"),
        (O::Suma, Tipo::Entero) => format!("culebra_sumar({a}, {b})"),
        (O::Resta, Tipo::Entero) => format!("culebra_restar({a}, {b})"),
        (O::Multiplicacion, Tipo::Entero) => format!("culebra_multiplicar({a}, {b})"),
        (O::DivisionEntera, Tipo::Entero) => format!("culebra_dividir_entero({a}, {b})"),
        (O::Residuo, Tipo::Entero) => format!("culebra_residuo({a}, {b})"),
        (O::Division, _) => format!("culebra_dividir({a}, {b})"),
        (O::DivisionEntera, _) => format!("culebra_dividir_piso({a}, {b})"),
        (O::Residuo, _) => format!("culebra_residuo_decimal({a}, {b})"),
        (O::Y, _) => format!("({a} && {b})"),
        (O::O, _) => format!("({a} || {b})"),
        (operador, Tipo::Texto) if operador.es_comparacion() => {
            format!("(&*{a} {} &*{b})", operador.simbolo())
        }
        (operador, _) => format!("({a} {} {b})", operador.simbolo()),
    }
}

/// Una expresión de Rust que se puede mostrar con `{}` tal como Culebra muestra ese valor.
fn mostrable(expresion: &Expresion) -> String {
    let rust = expresion_rust(expresion);
    match expresion.tipo {
        Tipo::Decimal => format!("culebra_decimal_a_texto({rust})"),
        Tipo::Booleano => format!("culebra_booleano_a_texto({rust})"),
        _ => rust,
    }
}

fn texto_rust(partes: &[Parte]) -> String {
    if let [Parte::Literal(texto)] = partes {
        return format!("Rc::<str>::from({texto:?})");
    }
    let mut formato = String::new();
    let mut valores = Vec::new();
    for parte in partes {
        match parte {
            Parte::Literal(texto) => {
                let escapado = format!("{texto:?}");
                let sin_comillas = &escapado[1..escapado.len() - 1];
                formato.push_str(&sin_comillas.replace('{', "{{").replace('}', "}}"));
            }
            Parte::Expresion(valor) => {
                formato.push_str("{}");
                valores.push(mostrable(valor));
            }
        }
    }
    format!(
        "Rc::<str>::from(format!(\"{formato}\", {}))",
        valores.join(", ")
    )
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::{lexico, semantico, sintactico};

    fn rust(fuente: &str) -> String {
        let programa = sintactico::analizar(&lexico::analizar(fuente).unwrap()).unwrap();
        generar(&semantico::revisar(&programa).unwrap(), "prueba.clb")
    }

    fn en_principal(cuerpo: &str) -> String {
        rust(&format!("función principal():\n{cuerpo}"))
    }

    #[test]
    fn hola_mundo() {
        let generado = en_principal("    imprimir(\"hola, mundo\")\n");
        assert!(generado.starts_with("// Generado por Culebra"));
        assert!(generado.contains(
            "fn cul_principal() {\n    // prueba.clb:2\n    println!(\"{}\", Rc::<str>::from(\"hola, mundo\"));\n}"
        ));
        assert!(generado.contains("fn main() {"));
    }

    #[test]
    fn escapa_comillas_y_saltos() {
        let generado = en_principal("    imprimir(\"dijo \\\"sí\\\"\\n\")\n");
        assert!(generado.contains(r#"Rc::<str>::from("dijo \"sí\"\n")"#));
    }

    #[test]
    fn texto_con_llaves() {
        let generado = en_principal("    x = 2\n    imprimir(\"{{x}} vale {x}\")\n");
        assert!(generado.contains(r#"Rc::<str>::from(format!("{{x}} vale {}", x))"#));
    }

    #[test]
    fn variables_y_aritmetica_revisada() {
        let generado = en_principal("    a = 7\n    b = a // 2 + a % 2\n");
        assert!(generado.contains("let mut a: i64 = 7_i64;"));
        assert!(generado.contains("let mut b: i64 = culebra_sumar(culebra_dividir_entero(a, 2_i64), culebra_residuo(a, 2_i64));"));
    }

    #[test]
    fn mezcla_de_entero_y_decimal() {
        let generado = en_principal("    x = 1 + 2.5\n");
        assert!(generado.contains("let mut x: f64 = (((1_i64) as f64) + 2.5_f64);"));
    }

    #[test]
    fn funcion_con_parametros() {
        let generado = rust(
            "función suma(a: Entero, b: Entero) -> Entero:\n    regresa a + b\nfunción principal():\n    imprimir(suma(1, 2))\n",
        );
        assert!(generado.contains("fn cul_suma(mut a: i64, mut b: i64) -> i64 {"));
        assert!(generado.contains("return culebra_sumar(a, b);"));
    }

    #[test]
    fn para_sin_paso_usa_un_rango_de_rust() {
        let generado = en_principal("    para i en rango(3):\n        imprimir(i)\n");
        assert!(generado.contains("for mut i in 0_i64..3_i64 {"));
    }

    #[test]
    fn para_con_paso_avanza_antes_del_cuerpo() {
        let generado = en_principal("    para i en rango(10, 0, -2):\n        imprimir(i)\n");
        let avance = generado
            .find("culebra_siguiente_0 = culebra_siguiente_0.checked_add")
            .unwrap();
        let cuerpo = generado.find("println!(\"{}\", i)").unwrap();
        assert!(avance < cuerpo);
    }

    #[test]
    fn nombres_que_rust_no_acepta_o_que_chocan_con_el_prefijo() {
        let generado = en_principal(
            "    _ = 1\n    v_match = 2\n    match = 3\n    imprimir(_, v_match, match)\n",
        );
        assert!(generado.contains("let mut v__: i64 = 1_i64;"));
        assert!(generado.contains("let mut v_v_match: i64 = 2_i64;"));
        assert!(generado.contains("let mut v_match: i64 = 3_i64;"));
    }

    #[test]
    fn nombres_reservados_por_rust() {
        let generado = en_principal("    match = 1\n    imprimir(match)\n");
        assert!(generado.contains("let mut v_match: i64 = 1_i64;"));
    }

    #[test]
    fn comparacion_de_textos() {
        let generado = en_principal("    a = \"x\"\n    si a < \"y\":\n        imprimir(a)\n");
        assert!(generado.contains("if (&*a.clone() < &*Rc::<str>::from(\"y\")) {"));
    }
}
