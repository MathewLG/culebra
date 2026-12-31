//! Genera el código Rust equivalente a un programa ya revisado.
//!
//! - Cada función de Culebra se vuelve una función de Rust con el prefijo `cul_`, y las
//!   funciones de apoyo usan el prefijo `culebra_`, para que ningún nombre del usuario
//!   choque con Rust ni con el código de apoyo.
//! - En esta fase todo valor grande se comparte contando referencias: un `Texto` es un
//!   `Rc<str>`, y una `Lista` o una estructura es un `Rc<RefCell<...>>`, porque en Culebra,
//!   como en Python, dos variables pueden apuntar a la misma lista y ver sus cambios. El
//!   análisis de propiedad de la fase 4 reemplazará esos conteos por movimientos y préstamos.
//! - Nunca se queda un préstamo del `RefCell` vivo mientras corre código del usuario: las
//!   lecturas pasan por funciones de apoyo que sueltan el préstamo al regresar.
//! - Las operaciones con `Entero` revisan desbordes y divisiones entre cero, y fallan con
//!   un mensaje en español en lugar del pánico en inglés de Rust.
//! - Antes de cada sentencia va un comentario con su línea en el archivo `.clb`.

use std::fmt::Write;

use crate::ast::{OperadorBinario, OperadorUnario};
use crate::ir::{
    Enumeracion, Estructura, Expresion, FormaExpresion, FormaSentencia, Fuente, Funcion, Parte,
    Patron, Programa, Sentencia, Tipo,
};

const APOYO: &str = r#"use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

#[track_caller]
fn culebra_falla(mensaje: &str) -> ! {
    panic!("{}", mensaje)
}

#[track_caller]
fn culebra_o<T>(valor: Option<T>, mensaje: &str) -> T {
    match valor {
        Some(valor) => valor,
        None => culebra_falla(mensaje),
    }
}

thread_local! {
    /// La línea de Culebra de un error: la que encontró el gancho de pánico en un hilo de un
    /// ciclo repartido, o la que el hilo principal pide reportar para ese error.
    static CULEBRA_LINEA: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Un error que ocurrió en otro hilo, en la línea `linea` del programa.
#[track_caller]
fn culebra_falla_en(mensaje: &str, linea: u32) -> ! {
    CULEBRA_LINEA.with(|c| c.set(linea));
    panic!("{}", mensaje)
}

thread_local! {
    /// En los hilos de un ciclo repartido, un error no se imprime ahí: lo informa el hilo
    /// principal, en el orden en que habría salido en secuencia.
    static CULEBRA_EN_HILO: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[track_caller]
fn culebra_mensaje_de(error: &(dyn std::any::Any + Send)) -> String {
    error
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| error.downcast_ref::<&str>().map(|m| m.to_string()))
        .unwrap_or_else(|| "error desconocido".to_string())
}

/// Cuántos hilos usar para un ciclo de `inicio` a `fin`: uno si no vale la pena repartirlo.
/// `CULEBRA_HILOS` cambia el número de núcleos.
#[track_caller]
fn culebra_hilos(inicio: i64, fin: i64) -> usize {
    static NUCLEOS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let nucleos = *NUCLEOS.get_or_init(|| {
        std::env::var("CULEBRA_HILOS")
            .ok()
            .and_then(|h| h.parse().ok())
            .unwrap_or_else(|| std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1))
            .max(1)
    });
    let vueltas = (fin as i128 - inicio as i128).max(0);
    nucleos.min(vueltas.min(usize::MAX as i128) as usize).max(1)
}

/// Calcula `vuelta(i)` para cada `i` de `inicio` a `fin`, repartido entre `hilos`. Regresa
/// los resultados en orden hasta la primera vuelta que falló, y el error de esa vuelta.
#[track_caller]
fn culebra_repartir<T: Send, F: Fn(i64) -> T + Sync>(
    inicio: i64,
    fin: i64,
    hilos: usize,
    vuelta: F,
) -> (Vec<T>, Option<(String, u32)>) {
    let vueltas = (fin - inicio) as usize;
    let tramo = vueltas.div_ceil(hilos);
    let vuelta = &vuelta;
    let partes: Vec<(Vec<T>, Option<(String, u32)>)> = std::thread::scope(|alcance| {
        let manijas: Vec<_> = (0..hilos)
            .map(|h| {
                let desde = (h * tramo).min(vueltas);
                let hasta = ((h + 1) * tramo).min(vueltas);
                std::thread::Builder::new()
                    .stack_size(64 * 1024 * 1024)
                    .spawn_scoped(alcance, move || {
                        CULEBRA_EN_HILO.with(|c| c.set(true));
                        let mut valores = Vec::with_capacity(hasta - desde);
                        for k in desde..hasta {
                            let i = inicio + k as i64;
                            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| vuelta(i))) {
                                Ok(valor) => valores.push(valor),
                                Err(error) => {
                                    let linea = CULEBRA_LINEA.with(|c| c.replace(0));
                                    return (valores, Some((culebra_mensaje_de(&*error), linea)));
                                }
                            }
                        }
                        (valores, None)
                    })
                    .unwrap_or_else(|_| culebra_falla("no se pudo crear un hilo"))
            })
            .collect();
        manijas
            .into_iter()
            .map(|m| m.join().unwrap_or_else(|_| culebra_falla("un hilo terminó mal")))
            .collect()
    });
    let mut todos = Vec::with_capacity(vueltas);
    for (valores, error) in partes {
        todos.extend(valores);
        if error.is_some() {
            return (todos, error);
        }
    }
    (todos, None)
}

/// Un Entero que va a una función de un crate, convertido al tipo entero que ella pide.
#[track_caller]
fn culebra_a_rust<T: TryFrom<i64>>(numero: i64) -> T {
    match T::try_from(numero) {
        Ok(convertido) => convertido,
        Err(_) => culebra_falla(&format!("el número {numero} no cabe en el tipo que pide el crate")),
    }
}

#[track_caller]
fn culebra_entero_de_rust<T: TryInto<i64>>(numero: T) -> i64 {
    match numero.try_into() {
        Ok(convertido) => convertido,
        Err(_) => culebra_falla("el crate regresó un número que no cabe en un Entero"),
    }
}

#[track_caller]
fn culebra_texto_de_rust<T: AsRef<str>>(texto: T) -> Rc<str> {
    Rc::from(texto.as_ref())
}

#[track_caller]
fn culebra_vista_indice<T: Copy>(vista: &[T], indice: i64) -> T {
    vista[culebra_posicion(indice, vista.len(), "de la lista", "elemento")]
}

#[track_caller]
fn culebra_sumar(a: i64, b: i64) -> i64 {
    culebra_o(a.checked_add(b), "una suma dio un resultado que no cabe en un Entero")
}

#[track_caller]
fn culebra_restar(a: i64, b: i64) -> i64 {
    culebra_o(a.checked_sub(b), "una resta dio un resultado que no cabe en un Entero")
}

#[track_caller]
fn culebra_multiplicar(a: i64, b: i64) -> i64 {
    culebra_o(a.checked_mul(b), "una multiplicación dio un resultado que no cabe en un Entero")
}

#[track_caller]
fn culebra_negar(a: i64) -> i64 {
    culebra_o(a.checked_neg(), "cambiar el signo dio un resultado que no cabe en un Entero")
}

/// División entera hacia abajo, como `//` en Python: -7 // 2 da -4.
#[track_caller]
fn culebra_dividir_entero(a: i64, b: i64) -> i64 {
    if b == 0 {
        culebra_falla("división entre cero");
    }
    let cociente = culebra_o(a.checked_div(b), "una división dio un resultado que no cabe en un Entero");
    if a % b != 0 && ((a < 0) != (b < 0)) { cociente - 1 } else { cociente }
}

/// Residuo con el signo del divisor, como `%` en Python: -7 % 2 da 1.
#[track_caller]
fn culebra_residuo(a: i64, b: i64) -> i64 {
    if b == 0 {
        culebra_falla("división entre cero");
    }
    let residuo = a.wrapping_rem(b);
    if residuo != 0 && ((residuo < 0) != (b < 0)) { residuo + b } else { residuo }
}

/// `**` con Enteros. Un exponente negativo daría un Decimal, así que es un error.
#[track_caller]
fn culebra_potencia(base: i64, exponente: i64) -> i64 {
    if exponente < 0 {
        culebra_falla("un exponente negativo da un Decimal; escribe decimal(base) ** exponente");
    }
    let resultado = u32::try_from(exponente).ok().and_then(|e| base.checked_pow(e));
    match (resultado, base) {
        (Some(valor), _) => valor,
        (None, 0 | 1) => base,
        (None, -1) => if exponente % 2 == 0 { 1 } else { -1 },
        (None, _) => culebra_falla("una potencia dio un resultado que no cabe en un Entero"),
    }
}

/// `**` con Decimales, con los mismos errores que Python en lugar de infinitos o números
/// complejos.
#[track_caller]
fn culebra_potencia_decimal(base: f64, exponente: f64) -> f64 {
    if base == 0.0 && exponente < 0.0 {
        culebra_falla("división entre cero");
    }
    if base < 0.0 && exponente.is_finite() && exponente.fract() != 0.0 {
        culebra_falla("una potencia con base negativa y exponente con decimales no da un número real");
    }
    // Con un exponente fijo como 0.5, LLVM cambia `powf` por una raíz cuadrada, que a veces
    // difiere en el último dígito del `pow` de C que usa Python. `black_box` lo evita.
    let resultado = base.powf(std::hint::black_box(exponente));
    if resultado.is_infinite() && base.is_finite() && exponente.is_finite() {
        culebra_falla("una potencia dio un resultado demasiado grande para un Decimal");
    }
    resultado
}

#[track_caller]
fn culebra_dividir(a: f64, b: f64) -> f64 {
    if b == 0.0 {
        culebra_falla("división entre cero");
    }
    a / b
}

/// `//` y `%` con Decimales calculados igual que CPython (`float_divmod`): 1 // 0.1 da 9.0,
/// no 10.0, porque 0.1 no es exactamente un décimo.
#[track_caller]
fn culebra_divmod_decimal(a: f64, b: f64) -> (f64, f64) {
    if b == 0.0 {
        culebra_falla("división entre cero");
    }
    let mut residuo = a % b;
    let mut cociente = (a - residuo) / b;
    if residuo != 0.0 {
        if (b < 0.0) != (residuo < 0.0) {
            residuo += b;
            cociente -= 1.0;
        }
    } else {
        residuo = 0.0_f64.copysign(b);
    }
    let piso = if cociente != 0.0 {
        let piso = cociente.floor();
        if cociente - piso > 0.5 { piso + 1.0 } else { piso }
    } else {
        0.0_f64.copysign(a / b)
    };
    (piso, residuo)
}

#[track_caller]
fn culebra_dividir_piso(a: f64, b: f64) -> f64 {
    culebra_divmod_decimal(a, b).0
}

#[track_caller]
fn culebra_residuo_decimal(a: f64, b: f64) -> f64 {
    culebra_divmod_decimal(a, b).1
}

#[track_caller]
fn culebra_a_entero(x: f64) -> i64 {
    if !x.is_finite() || x >= 9223372036854775808.0 || x < -9223372036854775808.0 {
        culebra_falla("este Decimal no cabe en un Entero");
    }
    x.trunc() as i64
}

/// Muestra un Decimal igual que `repr` en Python: los dígitos más cortos que reproducen
/// el número, en notación normal si el exponente está entre -4 y 15 ("3.0", "0.0001") y
/// en notación científica fuera de ese rango ("1e+16", "1e-05").
#[track_caller]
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

#[track_caller]
fn culebra_booleano_a_texto(b: bool) -> &'static str {
    if b { "verdadero" } else { "falso" }
}

#[track_caller]
fn culebra_unir(a: &str, b: &str) -> Rc<str> {
    // Un texto corto se arma en la pila: así se reserva memoria una sola vez, para el Rc.
    let largo = a.len() + b.len();
    if largo <= 64 {
        let mut espacio = [0u8; 64];
        espacio[..a.len()].copy_from_slice(a.as_bytes());
        espacio[a.len()..largo].copy_from_slice(b.as_bytes());
        // Los dos pedazos son UTF-8 válido, así que la unión también.
        return Rc::from(std::str::from_utf8(&espacio[..largo]).unwrap_or_default());
    }
    let mut unido = String::with_capacity(largo);
    unido.push_str(a);
    unido.push_str(b);
    Rc::from(unido)
}

/// Cómo se muestra un valor: `mostrar` es lo que imprime `imprimir`, y `repr` es como
/// aparece dentro de una lista o una estructura (los textos llevan comillas), igual que en Python.
trait CulebraMostrar {
    fn mostrar(&self) -> String;
    fn repr(&self) -> String {
        self.mostrar()
    }
}

impl CulebraMostrar for i64 {
    fn mostrar(&self) -> String {
        self.to_string()
    }
}

impl CulebraMostrar for f64 {
    fn mostrar(&self) -> String {
        culebra_decimal_a_texto(*self)
    }
}

impl CulebraMostrar for bool {
    fn mostrar(&self) -> String {
        culebra_booleano_a_texto(*self).to_string()
    }
}

impl CulebraMostrar for Rc<str> {
    fn mostrar(&self) -> String {
        self.to_string()
    }
    fn repr(&self) -> String {
        culebra_repr_texto(self)
    }
}

impl<T: CulebraMostrar> CulebraMostrar for CulebraLista<T> {
    fn mostrar(&self) -> String {
        let partes: Vec<String> = self.borrow().iter().map(CulebraMostrar::repr).collect();
        format!("[{}]", partes.join(", "))
    }
}

/// Un texto entre comillas como lo muestra `repr` en Python: comillas simples, salvo que
/// el texto tenga simples y no dobles.
#[track_caller]
fn culebra_repr_texto(texto: &str) -> String {
    let comilla = if texto.contains('\'') && !texto.contains('"') { '"' } else { '\'' };
    let mut resultado = String::with_capacity(texto.len() + 2);
    resultado.push(comilla);
    for c in texto.chars() {
        match c {
            '\\' => resultado.push_str("\\\\"),
            '\n' => resultado.push_str("\\n"),
            '\r' => resultado.push_str("\\r"),
            '\t' => resultado.push_str("\\t"),
            c if c == comilla => {
                resultado.push('\\');
                resultado.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                resultado.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => resultado.push(c),
        }
    }
    resultado.push(comilla);
    resultado
}

/// Las tuplas se muestran como en Python: `(1, 'a')`, y `(1,)` si tienen un solo elemento.
macro_rules! culebra_mostrar_tupla {
    ($($t:ident $i:tt),+) => {
        impl<$($t: CulebraMostrar),+> CulebraMostrar for ($($t,)+) {
            fn mostrar(&self) -> String {
                let partes: Vec<String> = vec![$(self.$i.repr()),+];
                if partes.len() == 1 {
                    format!("({},)", partes[0])
                } else {
                    format!("({})", partes.join(", "))
                }
            }
        }
    };
}
culebra_mostrar_tupla!(A 0);
culebra_mostrar_tupla!(A 0, B 1);
culebra_mostrar_tupla!(A 0, B 1, C 2);
culebra_mostrar_tupla!(A 0, B 1, C 2, D 3);
culebra_mostrar_tupla!(A 0, B 1, C 2, D 3, E 4);
culebra_mostrar_tupla!(A 0, B 1, C 2, D 3, E 4, F 5);
culebra_mostrar_tupla!(A 0, B 1, C 2, D 3, E 4, F 5, G 6);
culebra_mostrar_tupla!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7);

impl<T: CulebraMostrar> CulebraMostrar for Option<T> {
    fn mostrar(&self) -> String {
        match self {
            Some(valor) => format!("algo({})", valor.repr()),
            None => "nada".to_string(),
        }
    }
}

impl<T: CulebraMostrar, E: CulebraMostrar> CulebraMostrar for Result<T, E> {
    fn mostrar(&self) -> String {
        match self {
            Ok(valor) => format!("ok({})", valor.repr()),
            Err(error) => format!("error({})", error.repr()),
        }
    }
}

#[track_caller]
fn culebra_valor_opcion<T>(opcion: Option<T>) -> T {
    culebra_o(opcion, "se pidió el valor de una Opción que es nada")
}

#[track_caller]
fn culebra_valor_resultado<T, E: CulebraMostrar>(resultado: Result<T, E>) -> T {
    match resultado {
        Ok(valor) => valor,
        Err(error) => culebra_falla(&format!(
            "se pidió el valor de un Resultado que es error({})",
            error.repr()
        )),
    }
}

#[track_caller]
fn culebra_opcion_o<T>(opcion: Option<T>, otro: T) -> T {
    opcion.unwrap_or(otro)
}

#[track_caller]
fn culebra_resultado_o<T, E>(resultado: Result<T, E>, otro: T) -> T {
    resultado.unwrap_or(otro)
}

type CulebraLista<T> = Rc<RefCell<Vec<T>>>;

/// Un diccionario que recuerda el orden en que se agregaron las claves, como en Python.
struct CulebraDicc<K, V> {
    pares: Vec<(K, V)>,
    indice: HashMap<K, usize, CulebraHash>,
}

/// El índice de los diccionarios usa el hash de rustc (FxHash) en lugar de SipHash: es
/// varias veces más rápido con claves cortas, y aquí no hace falta resistir ataques.
#[derive(Default, Clone, Copy)]
struct CulebraHash;

impl std::hash::BuildHasher for CulebraHash {
    type Hasher = CulebraHasher;
    fn build_hasher(&self) -> CulebraHasher {
        CulebraHasher(0)
    }
}

struct CulebraHasher(u64);

impl CulebraHasher {
    fn agregar(&mut self, palabra: u64) {
        self.0 = (self.0.rotate_left(5) ^ palabra).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
}

impl std::hash::Hasher for CulebraHasher {
    fn write(&mut self, bytes: &[u8]) {
        let mut pedazos = bytes.chunks_exact(8);
        for pedazo in &mut pedazos {
            self.agregar(u64::from_le_bytes(pedazo.try_into().unwrap_or_default()));
        }
        let resto = pedazos.remainder();
        if !resto.is_empty() {
            let mut ultimo = [0u8; 8];
            ultimo[..resto.len()].copy_from_slice(resto);
            self.agregar(u64::from_le_bytes(ultimo));
        }
    }
    fn write_u8(&mut self, n: u8) {
        self.agregar(u64::from(n));
    }
    fn write_u64(&mut self, n: u64) {
        self.agregar(n);
    }
    fn write_usize(&mut self, n: usize) {
        self.agregar(n as u64);
    }
    fn finish(&self) -> u64 {
        self.0
    }
}

type CulebraDiccionario<K, V> = Rc<RefCell<CulebraDicc<K, V>>>;

impl<K: Eq + Hash + Clone, V> CulebraDicc<K, V> {
    fn poner(&mut self, clave: K, valor: V) {
        match self.indice.get(&clave) {
            Some(&posicion) => self.pares[posicion].1 = valor,
            None => {
                self.indice.insert(clave.clone(), self.pares.len());
                self.pares.push((clave, valor));
            }
        }
    }

    fn obtener(&self, clave: &K) -> Option<&V> {
        self.indice.get(clave).map(|&posicion| &self.pares[posicion].1)
    }

    fn quitar(&mut self, clave: &K) -> Option<V> {
        let posicion = self.indice.remove(clave)?;
        let (_, valor) = self.pares.remove(posicion);
        for otra in self.indice.values_mut() {
            if *otra > posicion {
                *otra -= 1;
            }
        }
        Some(valor)
    }
}

/// Como en Python, dos diccionarios son iguales si tienen las mismas claves con los mismos
/// valores, sin importar el orden.
impl<K: Eq + Hash + Clone, V: PartialEq> PartialEq for CulebraDicc<K, V> {
    fn eq(&self, otro: &Self) -> bool {
        self.pares.len() == otro.pares.len()
            && self.pares.iter().all(|(clave, valor)| otro.obtener(clave) == Some(valor))
    }
}

impl<K: CulebraMostrar, V: CulebraMostrar> CulebraMostrar for CulebraDiccionario<K, V> {
    fn mostrar(&self) -> String {
        let partes: Vec<String> = self
            .borrow()
            .pares
            .iter()
            .map(|(clave, valor)| format!("{}: {}", clave.repr(), valor.repr()))
            .collect();
        format!("{{{}}}", partes.join(", "))
    }
}

#[track_caller]
fn culebra_diccionario<K: Eq + Hash + Clone, V>(pares: Vec<(K, V)>) -> CulebraDiccionario<K, V> {
    let mut diccionario = CulebraDicc { pares: Vec::new(), indice: HashMap::default() };
    for (clave, valor) in pares {
        diccionario.poner(clave, valor);
    }
    Rc::new(RefCell::new(diccionario))
}

#[track_caller]
fn culebra_dicc_leer<K: Eq + Hash + Clone + CulebraMostrar, V: Clone>(
    diccionario: &CulebraDiccionario<K, V>,
    clave: K,
) -> V {
    match diccionario.borrow().obtener(&clave) {
        Some(valor) => valor.clone(),
        None => culebra_falla(&format!("la clave {} no está en el diccionario", clave.repr())),
    }
}

#[track_caller]
fn culebra_dicc_poner<K: Eq + Hash + Clone, V>(diccionario: &CulebraDiccionario<K, V>, clave: K, valor: V) {
    diccionario.borrow_mut().poner(clave, valor);
}

/// `diccionario[clave] = cambiar(diccionario.obtener(clave, otro))` con una sola búsqueda.
/// `cambiar` no lee el diccionario: el generador solo la usa cuando el resto de la expresión
/// son literales y variables.
#[track_caller]
fn culebra_dicc_actualizar<K: Eq + Hash + Clone, V: Clone>(
    diccionario: &CulebraDiccionario<K, V>,
    clave: &K,
    otro: V,
    cambiar: impl FnOnce(V) -> V,
) {
    let mut diccionario = diccionario.borrow_mut();
    match diccionario.indice.get(clave) {
        Some(&posicion) => {
            let actual = diccionario.pares[posicion].1.clone();
            diccionario.pares[posicion].1 = cambiar(actual);
        }
        None => {
            let valor = cambiar(otro);
            let posicion = diccionario.pares.len();
            diccionario.indice.insert(clave.clone(), posicion);
            diccionario.pares.push((clave.clone(), valor));
        }
    }
}

/// `diccionario[clave] += valor` con una sola búsqueda, con la misma regla que
/// [`culebra_dicc_actualizar`]. Como en Python, la clave ya tiene que estar.
#[track_caller]
fn culebra_dicc_cambiar<K: Eq + Hash + Clone + CulebraMostrar, V: Clone>(
    diccionario: &CulebraDiccionario<K, V>,
    clave: &K,
    cambiar: impl FnOnce(V) -> V,
) {
    let mut diccionario = diccionario.borrow_mut();
    match diccionario.indice.get(clave) {
        Some(&posicion) => {
            let actual = diccionario.pares[posicion].1.clone();
            diccionario.pares[posicion].1 = cambiar(actual);
        }
        None => culebra_falla(&format!("la clave {} no está en el diccionario", clave.repr())),
    }
}

#[track_caller]
fn culebra_dicc_tiene<K: Eq + Hash + Clone, V>(clave: &K, diccionario: &CulebraDiccionario<K, V>) -> bool {
    diccionario.borrow().indice.contains_key(clave)
}

#[track_caller]
fn culebra_dicc_largo<K, V>(diccionario: &CulebraDiccionario<K, V>) -> i64 {
    diccionario.borrow().pares.len() as i64
}

#[track_caller]
fn culebra_dicc_obtener<K: Eq + Hash + Clone, V: Clone>(
    diccionario: &CulebraDiccionario<K, V>,
    clave: &K,
) -> Option<V> {
    diccionario.borrow().obtener(clave).cloned()
}

#[track_caller]
fn culebra_dicc_obtener_o<K: Eq + Hash + Clone, V: Clone>(
    diccionario: &CulebraDiccionario<K, V>,
    clave: &K,
    otro: V,
) -> V {
    diccionario.borrow().obtener(clave).cloned().unwrap_or(otro)
}

#[track_caller]
fn culebra_dicc_claves<K: Clone, V>(diccionario: &CulebraDiccionario<K, V>) -> CulebraLista<K> {
    culebra_lista(diccionario.borrow().pares.iter().map(|(clave, _)| clave.clone()).collect())
}

#[track_caller]
fn culebra_dicc_valores<K, V: Clone>(diccionario: &CulebraDiccionario<K, V>) -> CulebraLista<V> {
    culebra_lista(diccionario.borrow().pares.iter().map(|(_, valor)| valor.clone()).collect())
}

#[track_caller]
fn culebra_dicc_quitar<K: Eq + Hash + Clone + CulebraMostrar, V>(
    diccionario: &CulebraDiccionario<K, V>,
    clave: &K,
) -> V {
    let quitado = diccionario.borrow_mut().quitar(clave);
    match quitado {
        Some(valor) => valor,
        None => culebra_falla(&format!("la clave {} no está en el diccionario", clave.repr())),
    }
}

#[track_caller]
fn culebra_dicc_limpiar<K, V>(diccionario: &CulebraDiccionario<K, V>) {
    let mut diccionario = diccionario.borrow_mut();
    diccionario.pares.clear();
    diccionario.indice.clear();
}

#[track_caller]
fn culebra_dicc_copiar<K: Eq + Hash + Clone, V: Clone>(
    diccionario: &CulebraDiccionario<K, V>,
) -> CulebraDiccionario<K, V> {
    culebra_diccionario(diccionario.borrow().pares.clone())
}

/// El siguiente par al recorrer el diccionario, o `None` al terminar. Como Python, falla
/// si el diccionario cambió de tamaño desde que empezó el recorrido.
#[track_caller]
fn culebra_dicc_siguiente<K: Clone, V: Clone>(
    diccionario: &CulebraDiccionario<K, V>,
    i: usize,
    largo: usize,
) -> Option<(K, V)> {
    let diccionario = diccionario.borrow();
    if diccionario.pares.len() != largo {
        culebra_falla("el diccionario cambió de tamaño mientras se recorría");
    }
    diccionario.pares.get(i).cloned()
}

/// Los números de `rango(inicio, fin, paso)`, para una comprensión.
#[track_caller]
fn culebra_rango(inicio: i64, fin: i64, paso: i64) -> Vec<i64> {
    if paso == 0 {
        culebra_falla("el paso de rango no puede ser cero");
    }
    let mut numeros = Vec::new();
    let mut actual = inicio;
    while (paso > 0 && actual < fin) || (paso < 0 && actual > fin) {
        numeros.push(actual);
        actual = match actual.checked_add(paso) {
            Some(siguiente) => siguiente,
            None => break,
        };
    }
    numeros
}

/// Ordena con claves ya calculadas. El orden es estable, también al ordenar de mayor a
/// menor, igual que `sort(key=..., reverse=True)` en Python.
#[track_caller]
fn culebra_reordenar<T, K: PartialOrd>(lista: &CulebraLista<T>, elementos: Vec<T>, claves: Vec<K>, descendente: bool) {
    let mut pares: Vec<(K, T)> = claves.into_iter().zip(elementos).collect();
    pares.sort_by(|a, b| {
        let orden = a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal);
        if descendente { orden.reverse() } else { orden }
    });
    *lista.borrow_mut() = pares.into_iter().map(|(_, elemento)| elemento).collect();
}

/// Los primeros `n` elementos, como `lista[:n]` en Python.
#[track_caller]
fn culebra_tomar<T: Clone>(lista: &CulebraLista<T>, n: i64) -> CulebraLista<T> {
    let elementos = lista.borrow();
    let largo = elementos.len() as i64;
    let fin = if n < 0 { (largo + n).max(0) } else { n.min(largo) };
    culebra_lista(elementos[..fin as usize].to_vec())
}

#[track_caller]
fn culebra_archivo_leer(ruta: &str) -> Rc<str> {
    match std::fs::read_to_string(ruta) {
        Ok(contenido) => Rc::from(contenido),
        Err(error) => {
            let motivo = match error.kind() {
                std::io::ErrorKind::NotFound => "no existe".to_string(),
                std::io::ErrorKind::PermissionDenied => "no tengo permiso para leerlo".to_string(),
                std::io::ErrorKind::InvalidData => "no es texto UTF-8".to_string(),
                _ => error.to_string(),
            };
            culebra_falla(&format!("no pude leer el archivo '{ruta}': {motivo}"))
        }
    }
}

// ---- Formato de textos: {x:.2f}, como format() de Python ----

enum CulebraValorFormato {
    Entero(i64),
    Decimal(f64),
    Otro(String),
}

trait CulebraFormato {
    fn valor_formato(self) -> CulebraValorFormato;
}

impl CulebraFormato for i64 {
    fn valor_formato(self) -> CulebraValorFormato {
        CulebraValorFormato::Entero(self)
    }
}

impl CulebraFormato for f64 {
    fn valor_formato(self) -> CulebraValorFormato {
        CulebraValorFormato::Decimal(self)
    }
}

impl CulebraFormato for bool {
    fn valor_formato(self) -> CulebraValorFormato {
        CulebraValorFormato::Otro(culebra_booleano_a_texto(self).to_string())
    }
}

impl<T: CulebraMostrar + ?Sized> CulebraFormato for &T {
    fn valor_formato(self) -> CulebraValorFormato {
        CulebraValorFormato::Otro(self.mostrar())
    }
}

/// Separa los dígitos enteros de a tres con `separador`.
fn culebra_agrupar(digitos: &str, separador: char) -> String {
    let (entera, resto) = match digitos.find(|c: char| !c.is_ascii_digit()) {
        Some(i) => digitos.split_at(i),
        None => (digitos, ""),
    };
    let mut agrupado = String::new();
    for (i, c) in entera.chars().enumerate() {
        if i > 0 && (entera.len() - i) % 3 == 0 {
            agrupado.push(separador);
        }
        agrupado.push(c);
    }
    agrupado.push_str(resto);
    agrupado
}

/// `format(valor, formato)` de Python, para el subconjunto que el compilador ya revisó.
fn culebra_formatear<V: CulebraFormato>(valor: V, formato: &str) -> Rc<str> {
    let c: Vec<char> = formato.chars().collect();
    let mut i = 0;
    let mut relleno = ' ';
    let mut alineacion = None;
    if c.len() >= 2 && matches!(c[1], '<' | '>' | '^') {
        relleno = c[0];
        alineacion = Some(c[1]);
        i = 2;
    } else if c.first().is_some_and(|x| matches!(x, '<' | '>' | '^')) {
        alineacion = Some(c[0]);
        i = 1;
    }
    let mut signo = '-';
    if c.get(i).is_some_and(|x| matches!(x, '+' | '-' | ' ')) {
        signo = c[i];
        i += 1;
    }
    let mut cero = false;
    if c.get(i) == Some(&'0') {
        cero = true;
        i += 1;
    }
    let mut ancho = 0usize;
    while let Some(d) = c.get(i).and_then(|x| x.to_digit(10)) {
        ancho = ancho * 10 + d as usize;
        i += 1;
    }
    let mut separador = None;
    if c.get(i).is_some_and(|x| matches!(x, ',' | '_')) {
        separador = Some(c[i]);
        i += 1;
    }
    let mut precision = None;
    if c.get(i) == Some(&'.') {
        i += 1;
        let mut p = 0usize;
        while let Some(d) = c.get(i).and_then(|x| x.to_digit(10)) {
            p = p * 10 + d as usize;
            i += 1;
        }
        precision = Some(p);
    }
    let tipo = c.get(i).copied();

    let (negativo, cuerpo, es_numero) = match valor.valor_formato() {
        CulebraValorFormato::Otro(texto) => (false, texto, false),
        CulebraValorFormato::Entero(n) if matches!(tipo, None | Some('d')) => {
            (n < 0, n.unsigned_abs().to_string(), true)
        }
        CulebraValorFormato::Entero(n) => {
            let x = n as f64;
            (x < 0.0, culebra_cuerpo_decimal(x.abs(), tipo, precision), true)
        }
        CulebraValorFormato::Decimal(x) => (
            x.is_sign_negative() && !x.is_nan(),
            culebra_cuerpo_decimal(x.abs(), tipo, precision),
            true,
        ),
    };
    let cuerpo = match separador {
        Some(s) if es_numero && cuerpo.starts_with(|c: char| c.is_ascii_digit()) => {
            culebra_agrupar(&cuerpo, s)
        }
        _ => cuerpo,
    };
    let prefijo = match (negativo, signo) {
        (true, _) => "-",
        (false, '+') if es_numero => "+",
        (false, ' ') if es_numero => " ",
        _ => "",
    };
    let largo = prefijo.chars().count() + cuerpo.chars().count();
    let falta = ancho.saturating_sub(largo);
    let texto = if falta == 0 {
        format!("{prefijo}{cuerpo}")
    } else if cero && alineacion.is_none() && es_numero {
        format!("{prefijo}{}{cuerpo}", "0".repeat(falta))
    } else {
        let lleno = |n: usize| relleno.to_string().repeat(n);
        match alineacion.unwrap_or(if es_numero { '>' } else { '<' }) {
            '<' => format!("{prefijo}{cuerpo}{}", lleno(falta)),
            '^' => format!("{}{prefijo}{cuerpo}{}", lleno(falta / 2), lleno(falta - falta / 2)),
            _ => format!("{}{prefijo}{cuerpo}", lleno(falta)),
        }
    };
    Rc::from(texto)
}

/// Los dígitos de un Decimal sin signo para los tipos f, e, % o ninguno.
fn culebra_cuerpo_decimal(x: f64, tipo: Option<char>, precision: Option<usize>) -> String {
    if x.is_nan() {
        return if tipo == Some('%') { "nan%".to_string() } else { "nan".to_string() };
    }
    if x.is_infinite() {
        return if tipo == Some('%') { "inf%".to_string() } else { "inf".to_string() };
    }
    let p = precision.unwrap_or(6);
    match tipo {
        Some('f') => format!("{x:.p$}"),
        Some('%') => format!("{:.p$}%", x * 100.0),
        Some('e') => {
            let cientifico = format!("{x:.p$e}");
            let (mantisa, exponente) = cientifico.split_once('e').unwrap_or((&cientifico, "0"));
            let exponente: i32 = exponente.parse().unwrap_or(0);
            let signo = if exponente < 0 { '-' } else { '+' };
            format!("{mantisa}e{signo}{:02}", exponente.abs())
        }
        _ => culebra_decimal_a_texto(x),
    }
}

// ---- Biblioteca estándar: integradas, es::mate, es::tiempo, es::azar ----

#[track_caller]
fn culebra_afirmar(condicion: bool) {
    if !condicion {
        culebra_falla("la afirmación falló");
    }
}

#[track_caller]
fn culebra_afirmar_con(condicion: bool, mensaje: &str) {
    if !condicion {
        culebra_falla(&format!("la afirmación falló: {mensaje}"));
    }
}

#[track_caller]
fn culebra_maximo<T: PartialOrd + Clone>(lista: &CulebraLista<T>) -> T {
    let elementos = lista.borrow();
    let mut mejor = culebra_o(elementos.first(), "max de una lista vacía");
    for elemento in elementos.iter().skip(1) {
        if elemento > mejor {
            mejor = elemento;
        }
    }
    mejor.clone()
}

#[track_caller]
fn culebra_minimo<T: PartialOrd + Clone>(lista: &CulebraLista<T>) -> T {
    let elementos = lista.borrow();
    let mut mejor = culebra_o(elementos.first(), "min de una lista vacía");
    for elemento in elementos.iter().skip(1) {
        if elemento < mejor {
            mejor = elemento;
        }
    }
    mejor.clone()
}

#[track_caller]
fn culebra_abs_entero(n: i64) -> i64 {
    culebra_o(n.checked_abs(), "abs dio un resultado que no cabe en un Entero")
}

fn culebra_abs_decimal(x: f64) -> f64 {
    x.abs()
}

#[track_caller]
fn culebra_suma_enteros(lista: &CulebraLista<i64>) -> i64 {
    let mut total: i64 = 0;
    for n in lista.borrow().iter() {
        total = culebra_o(total.checked_add(*n), "una suma dio un resultado que no cabe en un Entero");
    }
    total
}

fn culebra_suma_decimales(lista: &CulebraLista<f64>) -> f64 {
    lista.borrow().iter().fold(0.0, |total, x| total + x)
}

/// `round(x)` de Python: al par más cercano en los empates, y un Entero.
#[track_caller]
fn culebra_redondear(x: f64) -> i64 {
    culebra_a_entero(x.round_ties_even())
}

/// `round(x, n)` de Python: el Decimal más cercano al valor redondeado a `n` cifras, que
/// es lo que da formatear con `n` cifras y volver a leer.
#[track_caller]
fn culebra_redondear_a(x: f64, digitos: i64) -> f64 {
    if digitos < 0 {
        culebra_falla("redondear no acepta un número negativo de dígitos");
    }
    if !x.is_finite() || digitos > 340 {
        return x;
    }
    format!("{:.*}", digitos as usize, x).parse().unwrap_or(x)
}

fn culebra_ordenado<T: PartialOrd + Clone>(lista: &CulebraLista<T>) -> CulebraLista<T> {
    let mut elementos = lista.borrow().clone();
    elementos.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    culebra_lista(elementos)
}

fn culebra_mate_pi() -> f64 {
    std::f64::consts::PI
}

fn culebra_mate_e() -> f64 {
    std::f64::consts::E
}

#[track_caller]
fn culebra_mate_raiz(x: f64) -> f64 {
    if x < 0.0 {
        culebra_falla("no existe la raíz de un número negativo");
    }
    std::hint::black_box(x).sqrt()
}

#[track_caller]
fn culebra_mate_piso(x: f64) -> i64 {
    culebra_a_entero(x.floor())
}

#[track_caller]
fn culebra_mate_techo(x: f64) -> i64 {
    culebra_a_entero(x.ceil())
}

// `black_box` evita que LLVM calcule estas funciones al compilar con otra biblioteca
// matemática que la del sistema, que es la que usa Python.
fn culebra_mate_seno(x: f64) -> f64 {
    std::hint::black_box(x).sin()
}

fn culebra_mate_coseno(x: f64) -> f64 {
    std::hint::black_box(x).cos()
}

fn culebra_mate_tangente(x: f64) -> f64 {
    std::hint::black_box(x).tan()
}

#[track_caller]
fn culebra_mate_exp(x: f64) -> f64 {
    let resultado = std::hint::black_box(x).exp();
    if resultado.is_infinite() && x.is_finite() {
        culebra_falla("exp dio un resultado demasiado grande para un Decimal");
    }
    resultado
}

#[track_caller]
fn culebra_mate_log(x: f64) -> f64 {
    if x <= 0.0 {
        culebra_falla("el logaritmo solo existe para números positivos");
    }
    std::hint::black_box(x).ln()
}

#[track_caller]
fn culebra_mate_log10(x: f64) -> f64 {
    if x <= 0.0 {
        culebra_falla("el logaritmo solo existe para números positivos");
    }
    std::hint::black_box(x).log10()
}

fn culebra_tiempo_ahora() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn culebra_tiempo_reloj() -> f64 {
    static INICIO: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    INICIO.get_or_init(std::time::Instant::now).elapsed().as_secs_f64()
}

#[track_caller]
fn culebra_tiempo_dormir(segundos: f64) {
    if !(segundos >= 0.0) {
        culebra_falla("dormir no recibe un tiempo negativo");
    }
    std::thread::sleep(std::time::Duration::from_secs_f64(segundos));
}

/// El Mersenne Twister de Python (`random`), para que con la misma semilla salgan los mismos
/// números que en la traducción a Python.
struct CulebraAzar {
    estado: [u32; 624],
    indice: usize,
}

impl CulebraAzar {
    fn con_clave(clave: &[u32]) -> Self {
        let mut estado = [0u32; 624];
        estado[0] = 19650218;
        for i in 1..624 {
            estado[i] = 1812433253u32
                .wrapping_mul(estado[i - 1] ^ (estado[i - 1] >> 30))
                .wrapping_add(i as u32);
        }
        let (mut i, mut j) = (1usize, 0usize);
        for _ in 0..624.max(clave.len()) {
            estado[i] = (estado[i] ^ (estado[i - 1] ^ (estado[i - 1] >> 30)).wrapping_mul(1664525))
                .wrapping_add(clave[j])
                .wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= 624 {
                estado[0] = estado[623];
                i = 1;
            }
            if j >= clave.len() {
                j = 0;
            }
        }
        for _ in 0..623 {
            estado[i] = (estado[i] ^ (estado[i - 1] ^ (estado[i - 1] >> 30)).wrapping_mul(1566083941))
                .wrapping_sub(i as u32);
            i += 1;
            if i >= 624 {
                estado[0] = estado[623];
                i = 1;
            }
        }
        estado[0] = 0x8000_0000;
        CulebraAzar { estado, indice: 624 }
    }

    /// `random.seed(n)` con un entero: la clave son los bloques de 32 bits de |n|.
    fn con_semilla(semilla: i64) -> Self {
        let mut n = semilla.unsigned_abs();
        let mut clave = Vec::new();
        while n > 0 {
            clave.push(n as u32);
            n >>= 32;
        }
        if clave.is_empty() {
            clave.push(0);
        }
        Self::con_clave(&clave)
    }

    fn siguiente(&mut self) -> u32 {
        if self.indice >= 624 {
            for k in 0..624 {
                let y = (self.estado[k] & 0x8000_0000) | (self.estado[(k + 1) % 624] & 0x7fff_ffff);
                let mut nuevo = self.estado[(k + 397) % 624] ^ (y >> 1);
                if y & 1 != 0 {
                    nuevo ^= 0x9908_b0df;
                }
                self.estado[k] = nuevo;
            }
            self.indice = 0;
        }
        let mut y = self.estado[self.indice];
        self.indice += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^ (y >> 18)
    }

    /// `getrandbits(k)`: las palabras de 32 bits se juntan de la menos significativa a la más.
    fn bits(&mut self, mut k: u32) -> u64 {
        if k <= 32 {
            return (self.siguiente() >> (32 - k)) as u64;
        }
        let mut resultado = 0u64;
        let mut desplazamiento = 0;
        while k > 0 {
            let mut palabra = self.siguiente();
            if k < 32 {
                palabra >>= 32 - k;
            }
            resultado |= (palabra as u64) << desplazamiento;
            desplazamiento += 32;
            k = k.saturating_sub(32);
        }
        resultado
    }

    /// `_randbelow(n)`: un número en [0, n) sin sesgo.
    fn debajo_de(&mut self, n: u64) -> u64 {
        let k = 64 - n.leading_zeros();
        loop {
            let r = self.bits(k);
            if r < n {
                return r;
            }
        }
    }

    fn decimal(&mut self) -> f64 {
        let a = (self.siguiente() >> 5) as f64;
        let b = (self.siguiente() >> 6) as f64;
        (a * 67108864.0 + b) * (1.0 / 9007199254740992.0)
    }
}

thread_local! {
    static CULEBRA_AZAR: RefCell<Option<CulebraAzar>> = const { RefCell::new(None) };
}

fn culebra_con_azar<R>(usar: impl FnOnce(&mut CulebraAzar) -> R) -> R {
    CULEBRA_AZAR.with(|azar| {
        let mut azar = azar.borrow_mut();
        let generador = azar.get_or_insert_with(|| {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            CulebraAzar::con_clave(&[nanos as u32, (nanos >> 32) as u32, std::process::id()])
        });
        usar(generador)
    })
}

fn culebra_azar_semilla(semilla: i64) {
    CULEBRA_AZAR.with(|azar| *azar.borrow_mut() = Some(CulebraAzar::con_semilla(semilla)));
}

#[track_caller]
fn culebra_azar_entero(minimo: i64, maximo: i64) -> i64 {
    if maximo < minimo {
        culebra_falla("azar.entero necesita que el mínimo no pase del máximo");
    }
    let ancho = (maximo as i128 - minimo as i128 + 1) as u128;
    if ancho > u64::MAX as u128 {
        culebra_falla("el rango de azar.entero es demasiado grande");
    }
    let r = culebra_con_azar(|azar| azar.debajo_de(ancho as u64));
    (minimo as i128 + r as i128) as i64
}

fn culebra_azar_decimal() -> f64 {
    culebra_con_azar(|azar| azar.decimal())
}

#[track_caller]
fn culebra_azar_elegir<T: Clone>(lista: &CulebraLista<T>) -> T {
    let largo = lista.borrow().len();
    if largo == 0 {
        culebra_falla("no se puede elegir de una lista vacía");
    }
    let i = culebra_con_azar(|azar| azar.debajo_de(largo as u64)) as usize;
    lista.borrow()[i].clone()
}

fn culebra_azar_barajar<T>(lista: &CulebraLista<T>) {
    let mut elementos = lista.borrow_mut();
    for i in (1..elementos.len()).rev() {
        let j = culebra_con_azar(|azar| azar.debajo_de(i as u64 + 1)) as usize;
        elementos.swap(i, j);
    }
}

/// Escribe (o agrega al final de) un archivo, creándolo si no existe.
#[track_caller]
fn culebra_archivo_guardar(ruta: &str, texto: &str, agregar: bool) {
    use std::io::Write;
    let resultado = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(agregar)
        .truncate(!agregar)
        .open(ruta)
        .and_then(|mut archivo| archivo.write_all(texto.as_bytes()));
    if let Err(error) = resultado {
        let motivo = match error.kind() {
            std::io::ErrorKind::NotFound => "no existe la carpeta".to_string(),
            std::io::ErrorKind::PermissionDenied => "no tengo permiso para escribirlo".to_string(),
            _ => error.to_string(),
        };
        culebra_falla(&format!("no pude escribir el archivo '{ruta}': {motivo}"));
    }
}

#[track_caller]
fn culebra_archivo_escribir(ruta: &str, texto: &str) {
    culebra_archivo_guardar(ruta, texto, false);
}

#[track_caller]
fn culebra_archivo_agregar(ruta: &str, texto: &str) {
    culebra_archivo_guardar(ruta, texto, true);
}

#[track_caller]
fn culebra_archivo_borrar(ruta: &str) {
    if let Err(error) = std::fs::remove_file(ruta) {
        let motivo = match error.kind() {
            std::io::ErrorKind::NotFound => "no existe".to_string(),
            std::io::ErrorKind::PermissionDenied => "no tengo permiso para borrarlo".to_string(),
            _ => error.to_string(),
        };
        culebra_falla(&format!("no pude borrar el archivo '{ruta}': {motivo}"));
    }
}

fn culebra_archivo_existe(ruta: &str) -> bool {
    std::path::Path::new(ruta).exists()
}

/// Una línea de la entrada estándar, sin el salto de línea; `nada` al terminar la entrada.
fn culebra_leer_linea() -> Option<Rc<str>> {
    use std::io::Write;
    let _ = std::io::stdout().flush();
    let mut linea = String::new();
    match std::io::stdin().read_line(&mut linea) {
        Ok(0) | Err(_) => None,
        Ok(_) => {
            if linea.ends_with('\n') {
                linea.pop();
                if linea.ends_with('\r') {
                    linea.pop();
                }
            }
            Some(Rc::from(linea))
        }
    }
}

fn culebra_sistema_salir(codigo: i64) {
    use std::io::Write;
    let _ = std::io::stdout().flush();
    std::process::exit(codigo.clamp(0, 255) as i32);
}

fn culebra_sistema_variable(nombre: &str) -> Option<Rc<str>> {
    std::env::var(nombre).ok().map(Rc::from)
}

#[track_caller]
fn culebra_archivo_lineas(ruta: &str) -> CulebraLista<Rc<str>> {
    let contenido = culebra_archivo_leer(ruta);
    culebra_lista(contenido.lines().map(Rc::from).collect())
}

#[track_caller]
fn culebra_lista<T>(elementos: Vec<T>) -> CulebraLista<T> {
    Rc::new(RefCell::new(elementos))
}

/// Convierte un índice de Culebra en uno de Rust. Como en Python, un índice negativo
/// cuenta desde el final: -1 es el último.
#[track_caller]
fn culebra_posicion(indice: i64, largo: usize, de_que: &str, unidad: &str) -> usize {
    let real = if indice < 0 { indice.checked_add(largo as i64) } else { Some(indice) };
    match real {
        Some(real) if real >= 0 && (real as usize) < largo => real as usize,
        _ => culebra_falla(&format!(
            "el índice {indice} está fuera {de_que}, que tiene {largo} {unidad}{}",
            if largo == 1 { "" } else { "s" }
        )),
    }
}

#[track_caller]
fn culebra_largo<T>(lista: &CulebraLista<T>) -> i64 {
    lista.borrow().len() as i64
}

#[track_caller]
fn culebra_indice<T: Clone>(lista: &CulebraLista<T>, indice: i64) -> T {
    let elementos = lista.borrow();
    elementos[culebra_posicion(indice, elementos.len(), "de la lista", "elemento")].clone()
}

#[track_caller]
fn culebra_poner<T>(lista: &CulebraLista<T>, indice: i64, valor: T) {
    let mut elementos = lista.borrow_mut();
    let posicion = culebra_posicion(indice, elementos.len(), "de la lista", "elemento");
    elementos[posicion] = valor;
}

#[track_caller]
fn culebra_agregar<T>(lista: &CulebraLista<T>, valor: T) {
    lista.borrow_mut().push(valor);
}

#[track_caller]
fn culebra_sacar<T>(lista: &CulebraLista<T>) -> T {
    let sacado = lista.borrow_mut().pop();
    culebra_o(sacado, "no se puede sacar un elemento de una lista vacía")
}

#[track_caller]
fn culebra_sacar_en<T>(lista: &CulebraLista<T>, indice: i64) -> T {
    let mut elementos = lista.borrow_mut();
    if elementos.is_empty() {
        culebra_falla("no se puede sacar un elemento de una lista vacía");
    }
    let posicion = culebra_posicion(indice, elementos.len(), "de la lista", "elemento");
    elementos.remove(posicion)
}

/// Como `insert` en Python: un índice fuera de la lista inserta al principio o al final.
#[track_caller]
fn culebra_insertar<T>(lista: &CulebraLista<T>, indice: i64, valor: T) {
    let mut elementos = lista.borrow_mut();
    let largo = elementos.len() as i64;
    let posicion = if indice < 0 { (indice + largo).max(0) } else { indice.min(largo) };
    elementos.insert(posicion as usize, valor);
}

#[track_caller]
fn culebra_ordenar<T: PartialOrd>(lista: &CulebraLista<T>) {
    lista
        .borrow_mut()
        .sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
}

#[track_caller]
fn culebra_invertir<T>(lista: &CulebraLista<T>) {
    lista.borrow_mut().reverse();
}

#[track_caller]
fn culebra_limpiar<T>(lista: &CulebraLista<T>) {
    lista.borrow_mut().clear();
}

#[track_caller]
fn culebra_copiar<T: Clone>(lista: &CulebraLista<T>) -> CulebraLista<T> {
    culebra_lista(lista.borrow().clone())
}

#[track_caller]
fn culebra_esta_en<T: PartialEq>(valor: &T, lista: &CulebraLista<T>) -> bool {
    lista.borrow().contains(valor)
}

#[track_caller]
fn culebra_posicion_de<T: PartialEq + CulebraMostrar>(lista: &CulebraLista<T>, valor: &T) -> i64 {
    match lista.borrow().iter().position(|x| x == valor) {
        Some(posicion) => posicion as i64,
        None => culebra_falla(&format!("{} no está en la lista", valor.repr())),
    }
}

#[track_caller]
fn culebra_contar<T: PartialEq>(lista: &CulebraLista<T>, valor: &T) -> i64 {
    lista.borrow().iter().filter(|x| *x == valor).count() as i64
}

/// Lee algo de una estructura y suelta el préstamo antes de regresar.
#[track_caller]
fn culebra_leer<T, R>(objeto: &Rc<RefCell<T>>, leer: impl FnOnce(&T) -> R) -> R {
    leer(&objeto.borrow())
}

#[track_caller]
fn culebra_letra(texto: &str, indice: i64) -> Rc<str> {
    if texto.is_ascii() {
        let posicion = culebra_posicion(indice, texto.len(), "del texto", "letra");
        return Rc::from(&texto[posicion..posicion + 1]);
    }
    let largo = texto.chars().count();
    let posicion = culebra_posicion(indice, largo, "del texto", "letra");
    let mut espacio = [0u8; 4];
    texto.chars().nth(posicion).map(|c| Rc::from(&*c.encode_utf8(&mut espacio))).unwrap_or_else(|| Rc::from(""))
}

#[track_caller]
fn culebra_letras(texto: &str) -> Vec<Rc<str>> {
    texto.chars().map(|c| Rc::from(c.to_string())).collect()
}

#[track_caller]
fn culebra_texto_en(parte: &str, texto: &str) -> bool {
    texto.contains(parte)
}

/// Cambia las letras de un texto con `cambiar`, pero copia de un golpe cada tramo ASCII,
/// que en un texto en español es casi todo. `to_lowercase` y `to_uppercase` de Rust solo
/// toman ese atajo hasta la primera letra que no es ASCII.
fn culebra_cambiar_letras(
    texto: &str,
    ascii: fn(&mut str),
    cambiar: fn(char, &mut String),
) -> Rc<str> {
    let mut resultado = String::with_capacity(texto.len());
    let mut resto = texto;
    while !resto.is_empty() {
        let fin_ascii = resto.bytes().position(|b| !b.is_ascii()).unwrap_or(resto.len());
        if fin_ascii > 0 {
            let inicio = resultado.len();
            resultado.push_str(&resto[..fin_ascii]);
            ascii(&mut resultado[inicio..]);
            resto = &resto[fin_ascii..];
        }
        if let Some(letra) = resto.chars().next() {
            cambiar(letra, &mut resultado);
            resto = &resto[letra.len_utf8()..];
        }
    }
    Rc::from(resultado)
}

#[track_caller]
fn culebra_minusculas(texto: &str) -> Rc<str> {
    // La sigma mayúscula depende de dónde está en la palabra (σ o ς): eso lo resuelve Rust,
    // igual que Python.
    if texto.contains('Σ') {
        return Rc::from(texto.to_lowercase());
    }
    culebra_cambiar_letras(texto, str::make_ascii_lowercase, |letra, resultado| {
        resultado.extend(letra.to_lowercase())
    })
}

#[track_caller]
fn culebra_mayusculas(texto: &str) -> Rc<str> {
    culebra_cambiar_letras(texto, str::make_ascii_uppercase, |letra, resultado| {
        resultado.extend(letra.to_uppercase())
    })
}

/// Los espacios de `str.split()` y `str.strip()` de Python: los de Unicode y, además, los
/// separadores de control `\x1c` a `\x1f`, que Rust no cuenta como espacio.
fn culebra_es_espacio(letra: char) -> bool {
    matches!(
        letra,
        '\t'..='\r'
            | '\x1c'..='\x20'
            | '\u{85}'
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
    )
}

#[track_caller]
fn culebra_recortar(texto: &str) -> Rc<str> {
    Rc::from(texto.trim_matches(culebra_es_espacio))
}

/// Si el byte puede empezar un espacio: uno ASCII, o el primer byte de los espacios de
/// Unicode (todos empiezan con 0xC2, 0xE1, 0xE2 o 0xE3). Revisar el byte antes de leer la
/// letra entera es lo que hace rápido a `separar`.
const CULEBRA_PUEDE_SER_ESPACIO: [bool; 256] = {
    let mut tabla = [false; 256];
    let mut byte = 0;
    while byte < 256 {
        tabla[byte] = matches!(byte, 0x09..=0x0d | 0x1c..=0x20 | 0xc2 | 0xe1 | 0xe2 | 0xe3);
        byte += 1;
    }
    tabla
};

/// El largo en bytes del espacio que empieza en `posicion`, o `None` si ahí no hay uno.
fn culebra_espacio_en(texto: &str, posicion: usize) -> Option<usize> {
    if !CULEBRA_PUEDE_SER_ESPACIO[texto.as_bytes()[posicion] as usize] {
        return None;
    }
    let letra = texto[posicion..].chars().next()?;
    culebra_es_espacio(letra).then(|| letra.len_utf8())
}

#[track_caller]
fn culebra_separar(texto: &str) -> CulebraLista<Rc<str>> {
    // Una palabra con su espacio mide unos 6 bytes en español: reservar de una vez evita
    // que la lista crezca varias veces en cada línea.
    let mut palabras = Vec::with_capacity(texto.len() / 8 + 1);
    let mut posicion = 0;
    let mut inicio = None;
    while posicion < texto.len() {
        match culebra_espacio_en(texto, posicion) {
            Some(largo) => {
                if let Some(desde) = inicio.take() {
                    palabras.push(Rc::from(&texto[desde..posicion]));
                }
                posicion += largo;
            }
            None => {
                inicio.get_or_insert(posicion);
                posicion += 1;
                // Los bytes de en medio de una letra nunca empiezan un espacio.
                while posicion < texto.len() && !texto.is_char_boundary(posicion) {
                    posicion += 1;
                }
            }
        }
    }
    if let Some(desde) = inicio {
        palabras.push(Rc::from(&texto[desde..]));
    }
    culebra_lista(palabras)
}

#[track_caller]
fn culebra_separar_con(texto: &str, separador: &str) -> CulebraLista<Rc<str>> {
    if separador.is_empty() {
        culebra_falla("el separador no puede ser un texto vacío");
    }
    culebra_lista(texto.split(separador).map(Rc::from).collect())
}

#[track_caller]
fn culebra_reemplazar(texto: &str, viejo: &str, nuevo: &str) -> Rc<str> {
    Rc::from(texto.replace(viejo, nuevo))
}

#[track_caller]
fn culebra_empieza_con(texto: &str, inicio: &str) -> bool {
    texto.starts_with(inicio)
}

#[track_caller]
fn culebra_termina_con(texto: &str, fin: &str) -> bool {
    texto.ends_with(fin)
}

/// La posición (en letras) donde aparece `parte`, o -1 si no aparece, como `find` en Python.
#[track_caller]
fn culebra_buscar(texto: &str, parte: &str) -> i64 {
    match texto.find(parte) {
        Some(bytes) => texto[..bytes].chars().count() as i64,
        None => -1,
    }
}

#[track_caller]
fn culebra_contar_texto(texto: &str, parte: &str) -> i64 {
    texto.matches(parte).count() as i64
}

#[track_caller]
fn culebra_juntar(separador: &str, partes: &CulebraLista<Rc<str>>) -> Rc<str> {
    let partes = partes.borrow();
    let partes: Vec<&str> = partes.iter().map(|parte| &**parte).collect();
    Rc::from(partes.join(separador))
}
"#;

/// Lo que comparten el `main` de un programa y el de sus pruebas: de dónde vino un error.
const UBICACION: &str = r#"/// La ubicación en Culebra (1 + su posición en `CULEBRA_LINEAS`; 0 si no hay) de una línea
/// de este archivo, con la tabla de los comentarios `// archivo.clb:N` de cada sentencia.
fn culebra_ubicacion_de(linea_rust: u32) -> u32 {
    match CULEBRA_LINEAS.binary_search_by_key(&linea_rust, |(rust, _, _)| *rust) {
        Ok(i) => i as u32 + 1,
        Err(0) => 0,
        Err(i) => i as u32,
    }
}

fn culebra_ubicacion_texto(ubicacion: u32) -> Option<String> {
    let (_, archivo, linea) = CULEBRA_LINEAS.get((ubicacion as usize).checked_sub(1)?)?;
    Some(format!("{}:{linea}", CULEBRA_ARCHIVOS[*archivo as usize]))
}

/// El mensaje de un pánico y su ubicación en Culebra, que el hilo de una vuelta repartida
/// puede haber pedido.
fn culebra_error_de(informacion: &std::panic::PanicHookInfo) -> (String, u32) {
    let aqui = informacion.location().map(|l| culebra_ubicacion_de(l.line())).unwrap_or(0);
    let pedida = CULEBRA_LINEA.with(|c| c.replace(0));
    let ubicacion = if pedida > 0 { pedida } else { aqui };
    let mensaje = informacion
        .payload()
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| informacion.payload().downcast_ref::<&str>().copied())
        .unwrap_or("error desconocido")
        .to_string();
    (mensaje, ubicacion)
}
"#;

/// El `main` de `culebra probar`: corre cada función `prueba_*` y cuenta las que fallan.
const PRUEBAS: &str = r#"thread_local! {
    static CULEBRA_FALLA: RefCell<Option<(String, u32)>> = const { RefCell::new(None) };
}

fn main() {
    std::panic::set_hook(Box::new(|informacion| {
        let (mensaje, ubicacion) = culebra_error_de(informacion);
        if CULEBRA_EN_HILO.with(|c| c.get()) {
            CULEBRA_LINEA.with(|c| c.set(ubicacion));
            return;
        }
        CULEBRA_FALLA.with(|f| *f.borrow_mut() = Some((mensaje, ubicacion)));
    }));
    let mut fallaron = 0;
    for (nombre, prueba) in CULEBRA_PRUEBAS {
        match std::panic::catch_unwind(prueba) {
            Ok(()) => println!("bien    {nombre}"),
            Err(_) => {
                fallaron += 1;
                let (mensaje, ubicacion) = CULEBRA_FALLA
                    .with(|f| f.borrow_mut().take())
                    .unwrap_or_else(|| ("error desconocido".to_string(), 0));
                match culebra_ubicacion_texto(ubicacion) {
                    Some(donde) => println!("FALLÓ   {nombre}: {mensaje}\n         --> {donde}"),
                    None => println!("FALLÓ   {nombre}: {mensaje}"),
                }
            }
        }
    }
    let total = CULEBRA_PRUEBAS.len();
    println!();
    if fallaron == 0 && total == 1 {
        println!("1 prueba, bien");
    } else if fallaron == 0 {
        println!("{total} pruebas, todas bien");
    } else {
        let fallas = if fallaron == 1 { "falló" } else { "fallaron" };
        println!("{total} pruebas: {} bien, {fallaron} {fallas}", total - fallaron);
        std::process::exit(1);
    }
}
"#;

const PRINCIPAL: &str = r#"fn main() {
    std::panic::set_hook(Box::new(|informacion| {
        let (mensaje, ubicacion) = culebra_error_de(informacion);
        if CULEBRA_EN_HILO.with(|c| c.get()) {
            CULEBRA_LINEA.with(|c| c.set(ubicacion));
            return;
        }
        eprintln!("error al ejecutar el programa: {mensaje}");
        if let Some(donde) = culebra_ubicacion_texto(ubicacion) {
            eprintln!(" --> {donde}");
        }
    }));
    cul_principal();
}
"#;

/// Lo que convierte valores entre Culebra y Python en una extensión hecha con PyO3. Las
/// listas y diccionarios se copian al cruzar: Python no ve los cambios que la función les haga.
const PYTHON: &str = r#"
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};

trait CulebraAPython {
    fn a_python(&self, py: Python<'_>) -> PyObject;
}

impl CulebraAPython for i64 {
    fn a_python(&self, py: Python<'_>) -> PyObject {
        self.into_py(py)
    }
}

impl CulebraAPython for f64 {
    fn a_python(&self, py: Python<'_>) -> PyObject {
        self.into_py(py)
    }
}

impl CulebraAPython for bool {
    fn a_python(&self, py: Python<'_>) -> PyObject {
        self.into_py(py)
    }
}

impl CulebraAPython for () {
    fn a_python(&self, py: Python<'_>) -> PyObject {
        py.None()
    }
}

impl CulebraAPython for Rc<str> {
    fn a_python(&self, py: Python<'_>) -> PyObject {
        (&**self).into_py(py)
    }
}

impl<T: CulebraAPython> CulebraAPython for Option<T> {
    fn a_python(&self, py: Python<'_>) -> PyObject {
        match self {
            Some(valor) => valor.a_python(py),
            None => py.None(),
        }
    }
}

impl<T: CulebraAPython> CulebraAPython for CulebraLista<T> {
    fn a_python(&self, py: Python<'_>) -> PyObject {
        let elementos: Vec<PyObject> = self.borrow().iter().map(|e| e.a_python(py)).collect();
        PyList::new_bound(py, elementos).into_py(py)
    }
}

impl<K: CulebraAPython, V: CulebraAPython> CulebraAPython for CulebraDiccionario<K, V> {
    fn a_python(&self, py: Python<'_>) -> PyObject {
        let diccionario = PyDict::new_bound(py);
        for (clave, valor) in self.borrow().pares.iter() {
            let _ = diccionario.set_item(clave.a_python(py), valor.a_python(py));
        }
        diccionario.into_py(py)
    }
}

trait CulebraDePython: Sized {
    fn de_python(objeto: &Bound<'_, PyAny>) -> Option<Self>;
}

impl CulebraDePython for i64 {
    fn de_python(objeto: &Bound<'_, PyAny>) -> Option<Self> {
        objeto.extract::<i64>().ok()
    }
}

impl CulebraDePython for f64 {
    fn de_python(objeto: &Bound<'_, PyAny>) -> Option<Self> {
        objeto.extract::<f64>().ok()
    }
}

impl CulebraDePython for bool {
    fn de_python(objeto: &Bound<'_, PyAny>) -> Option<Self> {
        objeto.extract::<bool>().ok()
    }
}

impl CulebraDePython for Rc<str> {
    fn de_python(objeto: &Bound<'_, PyAny>) -> Option<Self> {
        objeto.extract::<String>().ok().map(|texto| Rc::from(texto.as_str()))
    }
}

impl<T: CulebraDePython> CulebraDePython for Option<T> {
    fn de_python(objeto: &Bound<'_, PyAny>) -> Option<Self> {
        if objeto.is_none() {
            Some(None)
        } else {
            T::de_python(objeto).map(Some)
        }
    }
}

impl<T: CulebraDePython> CulebraDePython for CulebraLista<T> {
    fn de_python(objeto: &Bound<'_, PyAny>) -> Option<Self> {
        let lista = objeto.downcast::<PyList>().ok()?;
        let mut elementos = Vec::with_capacity(lista.len());
        for elemento in lista.iter() {
            elementos.push(T::de_python(&elemento)?);
        }
        Some(culebra_lista(elementos))
    }
}

impl<K: CulebraDePython + Eq + Hash + Clone, V: CulebraDePython> CulebraDePython
    for CulebraDiccionario<K, V>
{
    fn de_python(objeto: &Bound<'_, PyAny>) -> Option<Self> {
        let diccionario = objeto.downcast::<PyDict>().ok()?;
        let mut pares = Vec::with_capacity(diccionario.len());
        for (clave, valor) in diccionario.iter() {
            pares.push((K::de_python(&clave)?, V::de_python(&valor)?));
        }
        Some(culebra_diccionario(pares))
    }
}

fn culebra_tipo_equivocado(
    funcion: &str,
    parametro: &str,
    tipo: &str,
    valor: &Bound<'_, PyAny>,
) -> PyErr {
    let recibido = valor
        .get_type()
        .name()
        .map(|nombre| nombre.to_string())
        .unwrap_or_default();
    pyo3::exceptions::PyTypeError::new_err(format!(
        "{funcion}: el parámetro '{parametro}' debe ser {tipo} y recibió un {recibido}"
    ))
}

/// Corre una función de Culebra: un error al ejecutar se vuelve un RuntimeError con el
/// mismo mensaje en español.
fn culebra_llamar<T>(funcion: impl FnOnce() -> T) -> PyResult<T> {
    let antes = CULEBRA_EN_HILO.with(|c| c.replace(true));
    let resultado = std::panic::catch_unwind(std::panic::AssertUnwindSafe(funcion));
    CULEBRA_EN_HILO.with(|c| c.set(antes));
    resultado.map_err(|error| {
        pyo3::exceptions::PyRuntimeError::new_err(culebra_mensaje_de(&*error))
    })
}
"#;

pub fn generar(programa: &Programa, archivo: &str) -> String {
    let mut rust = generar_sin_principal(programa, archivo);
    agregar_ubicaciones(&mut rust);
    rust.push_str(PRINCIPAL);
    rust
}

/// El programa de `culebra probar`: corre las funciones `pruebas` en orden.
pub fn generar_pruebas(programa: &Programa, archivo: &str, pruebas: &[String]) -> String {
    let mut rust = generar_sin_principal(programa, archivo);
    agregar_ubicaciones(&mut rust);
    let lista: Vec<String> = pruebas
        .iter()
        .map(|nombre| format!("({nombre:?}, cul_{nombre} as fn())"))
        .collect();
    let _ = writeln!(
        rust,
        "static CULEBRA_PRUEBAS: &[(&str, fn())] = &[{}];\n",
        lista.join(", ")
    );
    rust.push_str(PRUEBAS);
    rust
}

/// Agrega al final la tabla de ubicaciones: de cada comentario `// archivo.clb:N` que el
/// generador escribe antes de una sentencia, su línea en Rust, el archivo y la línea en
/// Culebra. Va al final para no mover ninguna de las líneas que describe.
fn agregar_ubicaciones(rust: &mut String) {
    let mut archivos: Vec<String> = Vec::new();
    let mut lineas = Vec::new();
    for (i, linea) in rust.lines().enumerate() {
        let Some(comentario) = linea.trim_start().strip_prefix("// ") else {
            continue;
        };
        let Some((archivo, numero)) = comentario.rsplit_once(':') else {
            continue;
        };
        let (Ok(numero), true) = (numero.parse::<u32>(), archivo.ends_with(".clb")) else {
            continue;
        };
        let indice = match archivos.iter().position(|a| a == archivo) {
            Some(indice) => indice,
            None => {
                archivos.push(archivo.to_string());
                archivos.len() - 1
            }
        };
        lineas.push(format!("({}, {indice}, {numero})", i + 1));
    }
    let _ = write!(
        rust,
        "\nstatic CULEBRA_ARCHIVOS: &[&str] = &{archivos:?};\nstatic CULEBRA_LINEAS: &[(u32, u16, u32)] = &[{}];\n\n",
        lineas.join(", ")
    );
    rust.push_str(UBICACION);
}

/// Si una función se puede llamar desde Python: sus tipos tienen equivalente directo.
pub fn exportable(tipo: &Tipo) -> bool {
    match tipo {
        Tipo::Entero | Tipo::Decimal | Tipo::Texto | Tipo::Booleano => true,
        Tipo::Lista(elemento) | Tipo::Opcion(elemento) => exportable(elemento),
        Tipo::Diccionario(clave, valor) => {
            matches!(**clave, Tipo::Entero | Tipo::Texto | Tipo::Booleano) && exportable(valor)
        }
        _ => false,
    }
}

/// El código de una extensión de Python hecha con PyO3: el programa, más una función de
/// Python por cada función de Culebra cuyos tipos cruzan la frontera. Regresa también los
/// avisos de las funciones que se quedaron fuera.
pub fn generar_modulo(programa: &Programa, archivo: &str, modulo: &str) -> (String, Vec<String>) {
    let mut rust = generar_sin_principal(programa, archivo);
    rust.push_str(PYTHON);
    let mut avisos = Vec::new();
    let mut exportadas = Vec::new();
    for funcion in &programa.funciones {
        // Los métodos reciben su estructura, que no cruza la frontera.
        if funcion.nombre == "principal" || funcion.nombre.contains(crate::ast::SEPARADOR_DE_METODO)
        {
            continue;
        }
        let fuera = funcion
            .parametros
            .iter()
            .map(|(_, tipo)| tipo)
            .chain((funcion.retorno != Tipo::Nada).then_some(&funcion.retorno))
            .find(|tipo| !exportable(tipo));
        if let Some(tipo) = fuera {
            avisos.push(format!(
                "la función '{}' no se exporta a Python porque usa {}",
                funcion.nombre,
                tipo.nombre()
            ));
            continue;
        }
        let parametros: Vec<String> = funcion
            .parametros
            .iter()
            .map(|(nombre, _)| format!("{}: &Bound<'_, PyAny>", variable(nombre)))
            .collect();
        let _ = writeln!(
            rust,
            "\n#[pyfunction]\n#[pyo3(name = \"{}\")]\nfn culebra_py_{}(py: Python<'_>{}{}) -> PyResult<PyObject> {{",
            funcion.nombre,
            funcion.nombre,
            if parametros.is_empty() { "" } else { ", " },
            parametros.join(", ")
        );
        let mut argumentos = Vec::new();
        for ((nombre, tipo), prestado) in funcion.parametros.iter().zip(&funcion.prestados) {
            let nombre = variable(nombre);
            let _ = writeln!(
                rust,
                "    let {nombre}: {} = CulebraDePython::de_python({nombre}).ok_or_else(|| culebra_tipo_equivocado(\"{}\", \"{nombre}\", \"{}\", {nombre}))?;",
                tipo_rust(tipo),
                funcion.nombre,
                tipo.nombre()
            );
            argumentos.push(if *prestado {
                format!("&{nombre}")
            } else {
                nombre
            });
        }
        let _ = writeln!(
            rust,
            "    culebra_llamar(|| cul_{}({})).map(|valor| valor.a_python(py))\n}}",
            funcion.nombre,
            argumentos.join(", ")
        );
        exportadas.push(funcion.nombre.clone());
    }
    let _ = writeln!(
        rust,
        "\n#[pymodule]\n#[pyo3(name = \"{modulo}\")]\nfn culebra_modulo(m: &Bound<'_, PyModule>) -> PyResult<()> {{"
    );
    rust.push_str(
        "    // Un error de Culebra se vuelve una excepción de Python; el mensaje no se imprime.\n    let anterior = std::panic::take_hook();\n    std::panic::set_hook(Box::new(move |informacion| {\n        if !CULEBRA_EN_HILO.with(|c| c.get()) {\n            anterior(informacion);\n        }\n    }));\n",
    );
    for nombre in &exportadas {
        let _ = writeln!(
            rust,
            "    m.add_function(wrap_pyfunction!(culebra_py_{nombre}, m)?)?;"
        );
    }
    rust.push_str("    Ok(())\n}\n");
    (rust, avisos)
}

/// El apoyo de `es::json`. Solo se agrega si el programa usa el módulo, porque nombra la
/// enumeración `Json` que ese módulo trae.
const JSON: &str = include_str!("apoyo/json.rs");

fn generar_sin_principal(programa: &Programa, archivo: &str) -> String {
    let mut generador = Generador {
        rust: String::new(),
        archivo: archivo.to_string(),
        contador: 0,
        enumeraciones: programa.enumeraciones.clone(),
        puras: crate::paralelo::funciones_puras(programa),
        en_paralelo: false,
        archivos: programa.archivos.clone(),
    };
    let _ = writeln!(
        generador.rust,
        "// Generado por Culebra {} a partir de {archivo}. No lo edites a mano.",
        env!("CARGO_PKG_VERSION")
    );
    generador.rust.push_str(
        "#![allow(non_snake_case, non_camel_case_types, dead_code, unused_mut, unused_variables, \
         unused_parens, unused_assignments, unreachable_code, while_true, uncommon_codepoints)]\n\n",
    );
    generador.rust.push_str(APOYO);
    if programa.usa_json {
        generador.rust.push_str(JSON);
    }
    for estructura in &programa.estructuras {
        generador.rust.push('\n');
        generador.estructura(estructura);
    }
    for enumeracion in &programa.enumeraciones {
        generador.rust.push('\n');
        generador.enumeracion(enumeracion);
    }
    for funcion in &programa.funciones {
        generador.rust.push('\n');
        generador.funcion(funcion);
    }
    generador.rust
}

struct Generador {
    rust: String,
    archivo: String,
    /// Para dar nombres únicos a las variables auxiliares de los ciclos.
    contador: usize,
    /// Para escribir los patrones de `coincidir`, que nombran los campos de cada variante.
    enumeraciones: Vec<Enumeracion>,
    /// Las funciones que se pueden llamar desde cualquier hilo.
    puras: std::collections::HashSet<String>,
    /// Si se está escribiendo el cuerpo de un ciclo repartido: lo de adentro va en secuencia.
    en_paralelo: bool,
    /// Los archivos del programa (ver `error::LINEAS_POR_ARCHIVO`).
    archivos: Vec<String>,
}

/// El archivo y la línea de una línea del programa, que en un programa de varios archivos
/// lleva el número de archivo (ver `error::LINEAS_POR_ARCHIVO`).
pub fn ubicar<'a>(linea: usize, archivos: &'a [String], principal: &'a str) -> (&'a str, usize) {
    let indice = linea / crate::error::LINEAS_POR_ARCHIVO;
    let local = linea % crate::error::LINEAS_POR_ARCHIVO;
    match archivos.get(indice) {
        Some(archivo) if indice > 0 => (archivo, local),
        _ => (principal, local),
    }
}

thread_local! {
    /// Mientras se escribe el cuerpo de un ciclo repartido, las listas que lee, con el número
    /// de su rebanada (`culebra_vista_N`), que es lo que el hilo puede tocar.
    static VISTAS: std::cell::RefCell<std::collections::HashMap<String, usize>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// La rebanada que reemplaza a una lista dentro de un ciclo repartido, si la hay.
fn vista(lista: &Expresion) -> Option<String> {
    let nombre = match &lista.forma {
        FormaExpresion::Variable(n) | FormaExpresion::Mover(n) | FormaExpresion::Prestado(n) => n,
        _ => return None,
    };
    VISTAS.with(|v| v.borrow().get(nombre).map(|k| format!("culebra_vista_{k}")))
}

impl Generador {
    fn estructura(&mut self, estructura: &Estructura) {
        let nombre = nombre_estructura(&estructura.nombre);
        self.rust.push_str("#[derive(PartialEq)]\n");
        let _ = writeln!(self.rust, "struct {nombre} {{");
        for (campo, tipo) in &estructura.campos {
            let _ = writeln!(self.rust, "    {}: {},", variable(campo), tipo_rust(tipo));
        }
        self.rust.push_str("}\n\n");
        let _ = writeln!(
            self.rust,
            "impl CulebraMostrar for Rc<RefCell<{nombre}>> {{"
        );
        self.rust.push_str("    fn mostrar(&self) -> String {\n");
        self.rust.push_str("        let o = self.borrow();\n");
        let formato: Vec<String> = estructura
            .campos
            .iter()
            .map(|(campo, _)| format!("{campo}={{}}"))
            .collect();
        let valores: Vec<String> = estructura
            .campos
            .iter()
            .map(|(campo, _)| format!("o.{}.repr()", variable(campo)))
            .collect();
        let _ = writeln!(
            self.rust,
            "        format!(\"{}({})\"{})",
            estructura.nombre,
            formato.join(", "),
            valores
                .iter()
                .map(|valor| format!(", {valor}"))
                .collect::<String>()
        );
        self.rust.push_str("    }\n}\n");
    }

    fn enumeracion(&mut self, enumeracion: &Enumeracion) {
        let nombre = nombre_enumeracion(&enumeracion.nombre);
        self.rust.push_str("#[derive(PartialEq)]\n");
        let _ = writeln!(self.rust, "enum {nombre} {{");
        for (variante, campos) in &enumeracion.variantes {
            if campos.is_empty() {
                let _ = writeln!(self.rust, "    {},", variable(variante));
            } else {
                let campos: Vec<String> = campos
                    .iter()
                    .map(|(campo, tipo)| format!("{}: {}", variable(campo), tipo_rust(tipo)))
                    .collect();
                let _ = writeln!(
                    self.rust,
                    "    {} {{ {} }},",
                    variable(variante),
                    campos.join(", ")
                );
            }
        }
        self.rust.push_str("}\n\n");
        let _ = writeln!(self.rust, "impl CulebraMostrar for Rc<{nombre}> {{");
        self.rust
            .push_str("    fn mostrar(&self) -> String {\n        match &**self {\n");
        for (variante, campos) in &enumeracion.variantes {
            let visible = format!("{}.{variante}", enumeracion.nombre);
            if campos.is_empty() {
                let _ = writeln!(
                    self.rust,
                    "            {nombre}::{} => \"{visible}\".to_string(),",
                    variable(variante)
                );
                continue;
            }
            let patrones: Vec<String> = campos
                .iter()
                .enumerate()
                .map(|(i, (campo, _))| format!("{}: culebra_c{i}", variable(campo)))
                .collect();
            let formato: Vec<String> = campos
                .iter()
                .map(|(campo, _)| format!("{campo}={{}}"))
                .collect();
            let valores: String = (0..campos.len())
                .map(|i| format!(", culebra_c{i}.repr()"))
                .collect();
            let _ = writeln!(
                self.rust,
                "            {nombre}::{} {{ {} }} => format!(\"{visible}({})\"{valores}),",
                variable(variante),
                patrones.join(", "),
                formato.join(", ")
            );
        }
        self.rust.push_str("        }\n    }\n}\n");
    }

    fn funcion(&mut self, funcion: &Funcion) {
        let parametros: Vec<String> = funcion
            .parametros
            .iter()
            .zip(&funcion.prestados)
            .map(|((nombre, tipo), &prestado)| {
                if prestado {
                    format!("{}: &{}", variable(nombre), tipo_rust(tipo))
                } else {
                    format!("mut {}: {}", variable(nombre), tipo_rust(tipo))
                }
            })
            .collect();
        let retorno = match &funcion.retorno {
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
        // El semántico ya revisó que todo camino regresa, pero Rust ve el tipo de la última
        // sentencia: código después de un `regresa` (que Python permite) dejaría un `()`.
        let termina_en_regresa = matches!(
            funcion.cuerpo.last().map(|s| &s.forma),
            Some(FormaSentencia::Regresa(_))
        );
        if funcion.retorno != Tipo::Nada && !termina_en_regresa {
            self.linea(1, "unreachable!()");
        }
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
        let (archivo, linea) = ubicar(sentencia.linea, &self.archivos, &self.archivo);
        let comentario = format!("// {archivo}:{linea}");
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
                    tipo_rust(tipo),
                    expresion_rust(valor)
                );
                self.linea(nivel, &texto);
            }
            FormaSentencia::Asignar { nombre, valor } => {
                let texto = format!("{} = {};", variable(nombre), expresion_rust(valor));
                self.linea(nivel, &texto);
            }
            FormaSentencia::AsignarIndice {
                objeto,
                indice,
                valor,
            } if matches!(objeto.tipo, Tipo::Diccionario(..)) => {
                let texto = if let Some(texto) = actualizar_diccionario(objeto, indice, valor) {
                    texto
                } else if usa_actual(valor) {
                    format!(
                        "{{ let culebra_objeto = {}; let culebra_i = {}; let culebra_actual = culebra_dicc_leer(culebra_objeto, culebra_i.clone()); let culebra_valor = {}; culebra_dicc_poner(culebra_objeto, culebra_i, culebra_valor); }}",
                        objeto_para_actualizar(objeto),
                        expresion_rust(indice),
                        expresion_rust(valor)
                    )
                } else {
                    format!(
                        "{{ let culebra_valor = {}; culebra_dicc_poner(&{}, {}, culebra_valor); }}",
                        expresion_rust(valor),
                        prestado(objeto),
                        expresion_rust(indice)
                    )
                };
                self.linea(nivel, &texto);
            }
            FormaSentencia::AsignarIndice {
                objeto,
                indice,
                valor,
            } => {
                // Python evalúa `a[i] = v` empezando por `v`, y `a[i] += v` empezando por `a[i]`.
                let texto = if usa_actual(valor) {
                    format!(
                        "{{ let culebra_objeto = {}; let culebra_i = {}; let culebra_actual = culebra_indice(culebra_objeto, culebra_i); let culebra_valor = {}; culebra_poner(culebra_objeto, culebra_i, culebra_valor); }}",
                        objeto_para_actualizar(objeto),
                        expresion_rust(indice),
                        expresion_rust(valor)
                    )
                } else {
                    format!(
                        "{{ let culebra_valor = {}; culebra_poner(&{}, {}, culebra_valor); }}",
                        expresion_rust(valor),
                        prestado(objeto),
                        expresion_rust(indice)
                    )
                };
                self.linea(nivel, &texto);
            }
            FormaSentencia::AsignarCampo {
                objeto,
                campo,
                valor,
            } => {
                let campo = variable(campo);
                let texto = if usa_actual(valor) {
                    format!(
                        "{{ let culebra_objeto = {}; let culebra_actual = culebra_leer(culebra_objeto, |o| o.{campo}.clone()); let culebra_valor = {}; culebra_objeto.borrow_mut().{campo} = culebra_valor; }}",
                        objeto_para_actualizar(objeto),
                        expresion_rust(valor)
                    )
                } else {
                    format!(
                        "{{ let culebra_valor = {}; {}.borrow_mut().{campo} = culebra_valor; }}",
                        expresion_rust(valor),
                        prestado(objeto)
                    )
                };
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
                ..
            } => {
                let plan = if self.en_paralelo {
                    None
                } else {
                    crate::paralelo::planear(sentencia, &self.puras).ok()
                };
                match plan {
                    Some(plan) => self.para_paralelo(nombre, inicio, fin, cuerpo, &plan, nivel),
                    None => self.para(&variable(nombre), inicio, fin, paso.as_ref(), cuerpo, nivel),
                }
            }
            FormaSentencia::ParaEn {
                variables,
                coleccion,
                cuerpo,
            } => {
                let n = self.contador;
                self.contador += 1;
                let prestar = crate::propiedad::se_presta_al_recorrer(coleccion, cuerpo);
                let (apertura, cierre) = recorrido(variables, coleccion, n, prestar);
                self.linea(nivel, &apertura);
                self.bloque(cuerpo, nivel + 1);
                self.linea(nivel, &cierre);
            }
            FormaSentencia::Regresa(Some(valor)) => {
                let texto = format!("return {};", expresion_rust(valor));
                self.linea(nivel, &texto);
            }
            FormaSentencia::Coincidir { valor, casos } => self.coincidir(valor, casos, nivel),
            FormaSentencia::Regresa(None) => self.linea(nivel, "return;"),
            FormaSentencia::Romper => self.linea(nivel, "break;"),
            FormaSentencia::Continuar => self.linea(nivel, "continue;"),
        }
    }

    /// `rango(inicio, fin)` se vuelve un rango de Rust. Con paso hace falta un ciclo propio,
    /// porque el paso puede ser negativo y se conoce hasta que el programa corre.
    /// Un ciclo que el análisis de [`crate::paralelo`] aprobó. Si al correr hay un solo
    /// núcleo, muy pocas vueltas, índices fuera de la lista, o la lista escrita es la misma
    /// que una leída, va en secuencia como siempre.
    fn para_paralelo(
        &mut self,
        nombre: &str,
        inicio: &Expresion,
        fin: &Expresion,
        cuerpo: &[Sentencia],
        plan: &crate::paralelo::Plan,
        nivel: usize,
    ) {
        let n = self.contador;
        self.contador += 1;
        let (inicio_v, fin_v, hilos_v) = (
            format!("culebra_inicio_{n}"),
            format!("culebra_fin_{n}"),
            format!("culebra_hilos_{n}"),
        );
        let (ultima, antes) = cuerpo.split_last().expect("el plan exige un cuerpo");
        // El valor de cada vuelta, y dónde se escribe o se acumula.
        let (valor, escrita) = match &plan.destino {
            crate::paralelo::Destino::Lista(lista) => {
                let FormaSentencia::AsignarIndice { valor, .. } = &ultima.forma else {
                    unreachable!("el plan exige que la última sentencia sea lista[i] = valor");
                };
                (valor, Some(prestado(lista)))
            }
            crate::paralelo::Destino::Acumulador(_) => {
                let (_, valor) = crate::paralelo::acumulacion(ultima)
                    .expect("el plan exige que la última sentencia acumule");
                (valor, None)
            }
        };
        let dentro = nivel + 1;
        self.linea(nivel, "{");
        self.linea(
            dentro,
            &format!("let {inicio_v}: i64 = {};", expresion_rust(inicio)),
        );
        self.linea(
            dentro,
            &format!("let {fin_v}: i64 = {};", expresion_rust(fin)),
        );
        self.linea(
            dentro,
            &format!("let {hilos_v} = culebra_hilos({inicio_v}, {fin_v});"),
        );
        // Si algún índice cae fuera de la lista, en secuencia sale el error en su vuelta; no
        // tiene caso calcular antes todas las demás.
        let mut condicion = format!("{hilos_v} > 1");
        if let Some(escrita) = &escrita {
            let _ = write!(
                condicion,
                " && {inicio_v} >= 0 && {fin_v} <= culebra_largo(&{escrita})"
            );
            for lista in &plan.leidas {
                let _ = write!(
                    condicion,
                    " && !Rc::ptr_eq(&{escrita}, &{})",
                    prestado(lista)
                );
            }
        }
        self.linea(dentro, &format!("if {condicion} {{"));
        let adentro = dentro + 1;
        // Cada lista leída se presta como rebanada, que sí puede cruzar entre hilos.
        for (k, lista) in plan.leidas.iter().enumerate() {
            self.linea(
                adentro,
                &format!("let culebra_lectura_{k} = {}.borrow();", prestado(lista)),
            );
            self.linea(
                adentro,
                &format!("let culebra_vista_{k}: &[_] = &culebra_lectura_{k};"),
            );
        }
        self.linea(
            adentro,
            &format!(
                "let (culebra_valores, culebra_error) = culebra_repartir({inicio_v}, {fin_v}, {hilos_v}, |{}: i64| -> {} {{",
                variable(nombre),
                tipo_rust(&valor.tipo)
            ),
        );
        VISTAS.with(|v| *v.borrow_mut() = crate::paralelo::vistas(plan));
        self.en_paralelo = true;
        self.bloque(antes, adentro + 1);
        let valor = expresion_rust(valor);
        self.linea(adentro + 1, &valor);
        self.en_paralelo = false;
        VISTAS.with(|v| v.borrow_mut().clear());
        self.linea(adentro, "});");
        // Los resultados se escriben, o se acumulan, en orden: si una vuelta falló, primero
        // quedan las anteriores y luego sale su error, como en secuencia.
        match &escrita {
            Some(escrita) => self.linea(
                adentro,
                &format!(
                    "for (culebra_k, culebra_valor) in culebra_valores.into_iter().enumerate() {{ culebra_poner(&{escrita}, {inicio_v} + culebra_k as i64, culebra_valor); }}"
                ),
            ),
            None => {
                let FormaSentencia::Asignar { nombre, valor: suma } = &ultima.forma else {
                    unreachable!("el plan exige que la última sentencia acumule");
                };
                // La misma operación de la última sentencia, con el valor de cada vuelta.
                let mut acumular = suma.clone();
                if let FormaExpresion::Binaria { derecha, .. } = &mut acumular.forma {
                    **derecha = Expresion {
                        tipo: derecha.tipo.clone(),
                        forma: FormaExpresion::Variable("valor·vuelta".to_string()),
                    };
                }
                let (archivo, linea) = ubicar(ultima.linea, &self.archivos, &self.archivo);
                self.linea(adentro, &format!("// {archivo}:{linea}"));
                self.linea(
                    adentro,
                    &format!(
                        "for valor·vuelta in culebra_valores {{ {} = {}; }}",
                        variable(nombre),
                        expresion_rust(&acumular)
                    ),
                );
            }
        }
        self.linea(
            adentro,
            "if let Some((culebra_mensaje, culebra_linea)) = culebra_error { culebra_falla_en(&culebra_mensaje, culebra_linea); }",
        );
        self.linea(dentro, "} else {");
        let texto = format!("for mut {} in {inicio_v}..{fin_v} {{", variable(nombre));
        self.linea(adentro, &texto);
        self.bloque(cuerpo, adentro + 1);
        self.linea(adentro, "}");
        self.linea(dentro, "}");
        self.linea(nivel, "}");
    }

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
        // Se evalúan en el orden escrito, como los argumentos de `range` en Python.
        self.linea(nivel, "{");
        self.linea(
            dentro,
            &format!("let mut {siguiente_v}: i64 = {};", expresion_rust(inicio)),
        );
        self.linea(
            dentro,
            &format!("let {fin_v}: i64 = {};", expresion_rust(fin)),
        );
        self.linea(
            dentro,
            &format!("let {paso_v}: i64 = {};", expresion_rust(paso)),
        );
        self.linea(dentro, &format!("if {paso_v} == 0 {{"));
        self.linea(
            dentro + 1,
            "culebra_falla(\"el paso de rango no puede ser cero\");",
        );
        self.linea(dentro, "}");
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

    fn coincidir(&mut self, valor: &Expresion, casos: &[(Patron, Vec<Sentencia>)], nivel: usize) {
        let n = self.contador;
        self.contador += 1;
        let valor_v = format!("culebra_m_{n}");
        let dentro = nivel + 1;
        self.linea(nivel, "{");
        self.linea(
            dentro,
            &format!("let {valor_v} = {};", expresion_rust(valor)),
        );
        let con_literales = casos
            .iter()
            .any(|(patron, _)| matches!(patron, Patron::Literal(_)));
        if con_literales {
            // Un Booleano con sus dos casos cubre todo: el último va en `else` para que
            // rustc sepa que no falta ningún camino.
            for (indice, (patron, cuerpo)) in casos.iter().enumerate() {
                let ultimo = indice + 1 == casos.len();
                let entrada = if indice == 0 { "" } else { "} else " };
                let texto = match patron {
                    Patron::Literal(literal) if !(ultimo && valor.tipo == Tipo::Booleano) => {
                        format!("{entrada}if {valor_v} == {} {{", expresion_rust(literal))
                    }
                    _ if indice == 0 => "{".to_string(),
                    _ => "} else {".to_string(),
                };
                self.linea(dentro, &texto);
                self.bloque(cuerpo, dentro + 1);
            }
            self.linea(dentro, "}");
            self.linea(nivel, "}");
            return;
        }
        let objetivo = match valor.tipo {
            Tipo::Enumeracion(_) => format!("&*{valor_v}"),
            _ => format!("&{valor_v}"),
        };
        self.linea(dentro, &format!("match {objetivo} {{"));
        for (patron, cuerpo) in casos {
            let (texto, enlaces) = match patron {
                Patron::Comodin | Patron::Literal(_) => ("_".to_string(), vec![]),
                Patron::Variante { variante, enlaces } => (
                    self.patron_rust(&valor.tipo, variante, enlaces),
                    enlaces.clone(),
                ),
            };
            self.linea(dentro + 1, &format!("{texto} => {{"));
            for (i, enlace) in enlaces.iter().enumerate() {
                if let Some((nombre, tipo)) = enlace {
                    self.linea(
                        dentro + 2,
                        &format!(
                            "let mut {}: {} = culebra_c{i}.clone();",
                            variable(nombre),
                            tipo_rust(tipo)
                        ),
                    );
                }
            }
            self.bloque(cuerpo, dentro + 2);
            self.linea(dentro + 1, "}");
        }
        self.linea(dentro, "}");
        self.linea(nivel, "}");
    }

    /// El patrón de Rust para una variante; el dato `i` queda en `culebra_c{i}` si se usa.
    fn patron_rust(
        &self,
        tipo: &Tipo,
        variante: &str,
        enlaces: &[Option<(String, Tipo)>],
    ) -> String {
        let dato = |i: usize| {
            if enlaces[i].is_some() {
                format!("culebra_c{i}")
            } else {
                "_".to_string()
            }
        };
        match (tipo, variante) {
            (Tipo::Opcion(_), "algo") => format!("Some({})", dato(0)),
            (Tipo::Opcion(_), _) => "None".to_string(),
            (Tipo::Resultado(..), "ok") => format!("Ok({})", dato(0)),
            (Tipo::Resultado(..), _) => format!("Err({})", dato(0)),
            (Tipo::Enumeracion(nombre), variante) => {
                let base = format!("{}::{}", nombre_enumeracion(nombre), variable(variante));
                let campos = self
                    .enumeraciones
                    .iter()
                    .find(|e| &e.nombre == nombre)
                    .and_then(|e| e.variantes.iter().find(|(v, _)| v == variante))
                    .map(|(_, campos)| campos.clone())
                    .unwrap_or_default();
                if campos.is_empty() {
                    return base;
                }
                let campos: Vec<String> = campos
                    .iter()
                    .enumerate()
                    .map(|(i, (campo, _))| format!("{}: {}", variable(campo), dato(i)))
                    .collect();
                format!("{base} {{ {} }}", campos.join(", "))
            }
            _ => "_".to_string(),
        }
    }
}

/// El código que abre y cierra un recorrido de `para` (o de una comprensión) sobre una
/// colección. Una lista se recorre por índice, revisando el largo en cada vuelta como
/// Python, para que el cuerpo pueda cambiarla sin que haya un préstamo abierto.
/// `prestar` indica que la colección se recorre prestada; si no, se recorre una copia de su
/// `Rc`, porque el cuerpo reasigna la variable.
fn recorrido(
    variables: &[String],
    coleccion: &Expresion,
    n: usize,
    prestar: bool,
) -> (String, String) {
    let valor = if prestar {
        prestado(coleccion)
    } else {
        expresion_rust(coleccion)
    };
    let primera = variable(&variables[0]);
    match &coleccion.tipo {
        Tipo::Texto => (
            format!("for mut {primera} in culebra_letras(&{valor}) {{"),
            "}".to_string(),
        ),
        Tipo::Diccionario(..) => {
            let segunda = variables
                .get(1)
                .map(|v| format!(" let mut {} = culebra_valor_{n};", variable(v)))
                .unwrap_or_default();
            (
                format!(
                    "{{ let culebra_dicc_{n} = &{valor}; let culebra_largo_{n} = culebra_dicc_largo(culebra_dicc_{n}) as usize; let mut culebra_i_{n}: usize = 0; while let Some((culebra_clave_{n}, culebra_valor_{n})) = culebra_dicc_siguiente(culebra_dicc_{n}, culebra_i_{n}, culebra_largo_{n}) {{ culebra_i_{n} += 1; let mut {primera} = culebra_clave_{n};{segunda}"
                ),
                "} }".to_string(),
            )
        }
        _ => {
            // Con varias variables, cada elemento es una tupla que se reparte.
            let destino = if variables.len() > 1 {
                let partes: Vec<String> = variables
                    .iter()
                    .map(|v| format!("mut {}", variable(v)))
                    .collect();
                format!("({},)", partes.join(", "))
            } else {
                format!("mut {primera}")
            };
            (
                format!(
                    "{{ let culebra_lista_{n} = &{valor}; let mut culebra_i_{n}: i64 = 0; while culebra_i_{n} < culebra_largo(culebra_lista_{n}) {{ let {destino} = culebra_indice(culebra_lista_{n}, culebra_i_{n}); culebra_i_{n} += 1;"
                ),
                "} }".to_string(),
            )
        }
    }
}

fn nombre_estructura(nombre: &str) -> String {
    format!("Est_{nombre}")
}

fn nombre_enumeracion(nombre: &str) -> String {
    format!("Enum_{nombre}")
}

fn tipo_rust(tipo: &Tipo) -> String {
    match tipo {
        Tipo::Entero => "i64".to_string(),
        Tipo::Decimal => "f64".to_string(),
        Tipo::Texto => "Rc<str>".to_string(),
        Tipo::Booleano => "bool".to_string(),
        Tipo::Nada => "()".to_string(),
        Tipo::Lista(elemento) => format!("CulebraLista<{}>", tipo_rust(elemento)),
        Tipo::Estructura(nombre) => format!("Rc<RefCell<{}>>", nombre_estructura(nombre)),
        Tipo::Enumeracion(nombre) => format!("Rc<{}>", nombre_enumeracion(nombre)),
        Tipo::Opcion(valor) => format!("Option<{}>", tipo_rust(valor)),
        Tipo::Resultado(valor, error) => {
            format!("Result<{}, {}>", tipo_rust(valor), tipo_rust(error))
        }
        Tipo::Diccionario(clave, valor) => {
            format!(
                "CulebraDiccionario<{}, {}>",
                tipo_rust(clave),
                tipo_rust(valor)
            )
        }
        Tipo::Tupla(elementos) => {
            let tipos: Vec<String> = elementos.iter().map(tipo_rust).collect();
            format!("({},)", tipos.join(", "))
        }
        Tipo::Funcion(parametros, retorno) => {
            let tipos: Vec<String> = parametros.iter().map(tipo_rust).collect();
            format!("Rc<dyn Fn({}) -> {}>", tipos.join(", "), tipo_rust(retorno))
        }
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
        || nombre.starts_with("Est_")
        || nombre.starts_with("Enum_")
        || nombre == "Rc"
        || nombre == "RefCell"
        || nombre == "CulebraLista"
        || nombre == "CulebraDicc"
        || nombre == "CulebraDiccionario"
        || nombre == "HashMap"
        || nombre == "Hash"
        || nombre == "CulebraMostrar"
        || matches!(nombre, "Some" | "None" | "Ok" | "Err" | "Option" | "Result")
    {
        format!("v_{nombre}")
    } else {
        nombre.to_string()
    }
}

/// Si una expresión usa el valor anterior de una asignación compuesta.
/// El objeto de `a[i] += v` o `a.campo += v`, como referencia: prestado si es una variable
/// (ver `propiedad::se_presta_al_asignar`), o una referencia a un valor temporal si no.
fn objeto_para_actualizar(objeto: &Expresion) -> String {
    match objeto.forma {
        FormaExpresion::Variable(_) | FormaExpresion::Mover(_) | FormaExpresion::Prestado(_) => {
            format!("&{}", prestado(objeto))
        }
        _ => format!("&{}", expresion_rust(objeto)),
    }
}

/// `d[k] = d.obtener(k, x) + y` y `d[k] += y` con una sola búsqueda en el diccionario, en
/// lugar de leer y luego poner. Solo cuando todo lo demás son literales y variables: así nada
/// puede tocar el diccionario mientras está prestado, ni cambia el orden de evaluación.
fn actualizar_diccionario(
    objeto: &Expresion,
    indice: &Expresion,
    valor: &Expresion,
) -> Option<String> {
    let diccionario = nombre_de_variable(objeto)?;
    if !es_simple(indice, diccionario) {
        return None;
    }
    let destino = format!("&{}, &{}", prestado(objeto), prestado(indice));
    if usa_actual(valor) {
        if !es_simple(valor, diccionario) {
            return None;
        }
        return Some(format!(
            "culebra_dicc_cambiar({destino}, |culebra_actual| {});",
            expresion_rust(valor)
        ));
    }
    let mut otro = None;
    let nuevo = sin_obtener(valor, diccionario, indice, &mut otro)?;
    let otro = otro?;
    Some(format!(
        "{{ let culebra_otro = {}; culebra_dicc_actualizar({destino}, culebra_otro, |culebra_actual| {}); }}",
        expresion_rust(&otro),
        expresion_rust(&nuevo)
    ))
}

fn nombre_de_variable(expresion: &Expresion) -> Option<&str> {
    match &expresion.forma {
        FormaExpresion::Variable(nombre)
        | FormaExpresion::Mover(nombre)
        | FormaExpresion::Prestado(nombre) => Some(nombre),
        _ => None,
    }
}

/// Si la expresión solo tiene literales, variables distintas del diccionario, operaciones
/// entre ellos y el valor actual: nada que pueda leer o cambiar el diccionario.
fn es_simple(expresion: &Expresion, diccionario: &str) -> bool {
    match &expresion.forma {
        FormaExpresion::Entero(_)
        | FormaExpresion::Decimal(_)
        | FormaExpresion::Booleano(_)
        | FormaExpresion::Actual => true,
        FormaExpresion::Texto(partes) => partes
            .iter()
            .all(|parte| matches!(parte, Parte::Literal(_))),
        FormaExpresion::Variable(nombre)
        | FormaExpresion::Mover(nombre)
        | FormaExpresion::Prestado(nombre) => nombre != diccionario,
        FormaExpresion::ADecimal(valor) => es_simple(valor, diccionario),
        FormaExpresion::Binaria {
            izquierda, derecha, ..
        } => es_simple(izquierda, diccionario) && es_simple(derecha, diccionario),
        _ => false,
    }
}

/// La misma clave: la misma variable, se lea como se lea, o el mismo literal.
fn misma_clave(a: &Expresion, b: &Expresion) -> bool {
    match (nombre_de_variable(a), nombre_de_variable(b)) {
        (Some(x), Some(y)) => x == y,
        (None, None) => a.forma == b.forma,
        _ => false,
    }
}

/// `valor` con su único `diccionario.obtener(indice, otro)` cambiado por el valor actual, y
/// `otro` aparte. `None` si no hay exactamente uno o si algo más no es simple.
fn sin_obtener(
    valor: &Expresion,
    diccionario: &str,
    indice: &Expresion,
    otro: &mut Option<Expresion>,
) -> Option<Expresion> {
    match &valor.forma {
        FormaExpresion::Metodo {
            objeto,
            metodo,
            argumentos,
        } if metodo == "obtener"
            && nombre_de_variable(objeto) == Some(diccionario)
            && otro.is_none() =>
        {
            let [clave, por_omision] = argumentos.as_slice() else {
                return None;
            };
            if !misma_clave(clave, indice) || !es_simple(por_omision, diccionario) {
                return None;
            }
            *otro = Some(por_omision.clone());
            Some(Expresion {
                tipo: valor.tipo.clone(),
                forma: FormaExpresion::Actual,
            })
        }
        FormaExpresion::Binaria {
            operador,
            izquierda,
            derecha,
        } => {
            let izquierda = sin_obtener(izquierda, diccionario, indice, otro)?;
            let derecha = sin_obtener(derecha, diccionario, indice, otro)?;
            Some(Expresion {
                tipo: valor.tipo.clone(),
                forma: FormaExpresion::Binaria {
                    operador: *operador,
                    izquierda: Box::new(izquierda),
                    derecha: Box::new(derecha),
                },
            })
        }
        FormaExpresion::ADecimal(dentro) => Some(Expresion {
            tipo: valor.tipo.clone(),
            forma: FormaExpresion::ADecimal(Box::new(sin_obtener(
                dentro,
                diccionario,
                indice,
                otro,
            )?)),
        }),
        _ if es_simple(valor, diccionario) => Some(valor.clone()),
        _ => None,
    }
}

fn usa_actual(expresion: &Expresion) -> bool {
    match &expresion.forma {
        FormaExpresion::Actual => true,
        FormaExpresion::Binaria {
            izquierda, derecha, ..
        } => usa_actual(izquierda) || usa_actual(derecha),
        FormaExpresion::ADecimal(valor) => usa_actual(valor),
        _ => false,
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
        FormaExpresion::Variable(nombre) if !expresion.tipo.es_copia() => {
            format!("{}.clone()", variable(nombre))
        }
        FormaExpresion::Variable(nombre) | FormaExpresion::Mover(nombre) => variable(nombre),
        // Solo aparece donde el valor se presta; ahí lo atiende `prestado`.
        FormaExpresion::Prestado(nombre) => format!("(*{})", variable(nombre)),
        FormaExpresion::Actual if !expresion.tipo.es_copia() => {
            "culebra_actual.clone()".to_string()
        }
        FormaExpresion::Actual => "culebra_actual".to_string(),
        FormaExpresion::Tupla(elementos) => {
            let partes: Vec<String> = elementos.iter().map(expresion_rust).collect();
            format!("({},)", partes.join(", "))
        }
        FormaExpresion::FuncionNombrada {
            nombre,
            referencias,
        } => {
            let Tipo::Funcion(parametros, _) = &expresion.tipo else {
                unreachable!("una función nombrada es una Función");
            };
            let declarados: Vec<String> = parametros
                .iter()
                .enumerate()
                .map(|(i, tipo)| format!("culebra_p{i}: {}", tipo_rust(tipo)))
                .collect();
            let argumentos: Vec<String> = referencias
                .iter()
                .enumerate()
                .map(|(i, &prestado)| {
                    if prestado {
                        format!("&culebra_p{i}")
                    } else {
                        format!("culebra_p{i}")
                    }
                })
                .collect();
            format!(
                "{{ let culebra_f: {} = Rc::new(|{}| cul_{nombre}({})); culebra_f }}",
                tipo_rust(&expresion.tipo),
                declarados.join(", "),
                argumentos.join(", ")
            )
        }
        FormaExpresion::Anonima {
            parametros,
            capturas,
            cuerpo,
        } => {
            let mut texto = String::from("{ ");
            for (nombre, valor) in capturas {
                let valor = match &valor.forma {
                    FormaExpresion::Prestado(original) if !valor.tipo.es_copia() => {
                        format!("{}.clone()", variable(original))
                    }
                    _ => expresion_rust(valor),
                };
                let _ = write!(texto, "let {} = {valor}; ", variable(nombre));
            }
            let declarados: Vec<String> = parametros
                .iter()
                .map(|(nombre, tipo)| format!("{}: {}", variable(nombre), tipo_rust(tipo)))
                .collect();
            let _ = write!(
                texto,
                "let culebra_f: {} = Rc::new(move |{}| {{ {} }}); culebra_f }}",
                tipo_rust(&expresion.tipo),
                declarados.join(", "),
                expresion_rust(cuerpo)
            );
            texto
        }
        FormaExpresion::LlamarValor {
            funcion,
            argumentos,
        } => {
            let funcion = match &funcion.forma {
                FormaExpresion::Variable(nombre) | FormaExpresion::Mover(nombre) => {
                    variable(nombre)
                }
                FormaExpresion::Prestado(nombre) => format!("(*{})", variable(nombre)),
                _ => format!("({})", expresion_rust(funcion)),
            };
            let argumentos: Vec<String> = argumentos.iter().map(expresion_rust).collect();
            format!("{funcion}({})", argumentos.join(", "))
        }
        FormaExpresion::ElementoTupla { tupla, indice } => {
            // Se lee el elemento sin copiar toda la tupla.
            let tupla = match &tupla.forma {
                FormaExpresion::Variable(nombre) | FormaExpresion::Mover(nombre) => {
                    variable(nombre)
                }
                FormaExpresion::Prestado(nombre) => format!("(*{})", variable(nombre)),
                _ => format!("({})", expresion_rust(tupla)),
            };
            if expresion.tipo.es_copia() {
                format!("{tupla}.{indice}")
            } else {
                format!("{tupla}.{indice}.clone()")
            }
        }
        FormaExpresion::Llamada {
            nombre,
            argumentos,
            orden: None,
            referencias,
        } => {
            let argumentos: Vec<String> = argumentos
                .iter()
                .zip(referencias)
                .map(|(argumento, &referencia)| argumento_rust(argumento, referencia))
                .collect();
            format!("cul_{nombre}({})", argumentos.join(", "))
        }
        // Con argumentos con nombre en otro orden, se evalúan en el orden escrito, como Python.
        FormaExpresion::Llamada {
            nombre,
            argumentos,
            orden: Some(orden),
            referencias,
        } => {
            let mut texto = String::from("{ ");
            for parametro in orden {
                let _ = write!(
                    texto,
                    "let culebra_p{parametro} = {}; ",
                    argumento_rust(&argumentos[*parametro], referencias[*parametro])
                );
            }
            let nombres: Vec<String> = (0..argumentos.len())
                .map(|parametro| format!("culebra_p{parametro}"))
                .collect();
            let _ = write!(texto, "cul_{nombre}({}) }}", nombres.join(", "));
            texto
        }
        FormaExpresion::Lista(elementos) => {
            let Tipo::Lista(elemento) = &expresion.tipo else {
                unreachable!("una lista siempre tiene tipo Lista");
            };
            let elementos: Vec<String> = elementos.iter().map(expresion_rust).collect();
            format!(
                "culebra_lista::<{}>(vec![{}])",
                tipo_rust(elemento),
                elementos.join(", ")
            )
        }
        FormaExpresion::Construir { estructura, campos } => {
            let campos: Vec<String> = campos
                .iter()
                .map(|(campo, valor)| format!("{}: {}", variable(campo), expresion_rust(valor)))
                .collect();
            format!(
                "Rc::new(RefCell::new({} {{ {} }}))",
                nombre_estructura(estructura),
                campos.join(", ")
            )
        }
        FormaExpresion::Campo { objeto, campo } => format!(
            "culebra_leer(&{}, |o| o.{}.clone())",
            prestado(objeto),
            variable(campo)
        ),
        FormaExpresion::Indice { objeto, indice }
            if matches!(objeto.tipo, Tipo::Diccionario(..)) =>
        {
            format!(
                "culebra_dicc_leer(&{}, {})",
                prestado(objeto),
                expresion_rust(indice)
            )
        }
        FormaExpresion::Indice { objeto, indice } if objeto.tipo == Tipo::Texto => format!(
            "culebra_letra(&{}, {})",
            prestado(objeto),
            expresion_rust(indice)
        ),
        FormaExpresion::Indice { objeto, indice } if vista(objeto).is_some() => format!(
            "culebra_vista_indice({}, {})",
            vista(objeto).unwrap_or_default(),
            expresion_rust(indice)
        ),
        FormaExpresion::Indice { objeto, indice } => format!(
            "culebra_indice(&{}, {})",
            prestado(objeto),
            expresion_rust(indice)
        ),
        FormaExpresion::Metodo {
            objeto,
            metodo,
            argumentos,
        } => metodo_rust(objeto, metodo, argumentos),
        FormaExpresion::Biblioteca {
            funcion,
            argumentos,
        } => {
            // Los valores compartidos se prestan; los números se pasan tal cual.
            let argumentos: Vec<String> = argumentos
                .iter()
                .map(|argumento| {
                    if argumento.tipo.es_copia() {
                        expresion_rust(argumento)
                    } else {
                        format!("&{}", prestado(argumento))
                    }
                })
                .collect();
            format!("culebra_{funcion}({})", argumentos.join(", "))
        }
        FormaExpresion::Argumentos => {
            "culebra_lista(std::env::args().skip(1).map(|a| Rc::from(a.as_str())).collect::<Vec<Rc<str>>>())".to_string()
        }
        FormaExpresion::Nada => format!("None::<{}>", tipo_interno(&expresion.tipo, 0)),
        FormaExpresion::Algo(valor) => format!("Some({})", expresion_rust(valor)),
        FormaExpresion::Ok(valor) => format!(
            "Ok::<{}, {}>({})",
            tipo_interno(&expresion.tipo, 0),
            tipo_interno(&expresion.tipo, 1),
            expresion_rust(valor)
        ),
        FormaExpresion::Error(valor) => format!(
            "Err::<{}, {}>({})",
            tipo_interno(&expresion.tipo, 0),
            tipo_interno(&expresion.tipo, 1),
            expresion_rust(valor)
        ),
        FormaExpresion::Variante {
            enumeracion,
            variante,
            campos,
        } => {
            let base = format!(
                "{}::{}",
                nombre_enumeracion(enumeracion),
                variable(variante)
            );
            if campos.is_empty() {
                format!("Rc::new({base})")
            } else {
                let campos: Vec<String> = campos
                    .iter()
                    .map(|(campo, valor)| format!("{}: {}", variable(campo), expresion_rust(valor)))
                    .collect();
                format!("Rc::new({base} {{ {} }})", campos.join(", "))
            }
        }
        FormaExpresion::Probar(valor) => format!("({})?", expresion_rust(valor)),
        FormaExpresion::Imprimir(argumentos) => {
            if argumentos.is_empty() {
                return "println!()".to_string();
            }
            let formato = vec!["{}"; argumentos.len()].join(" ");
            // Python evalúa todos los argumentos antes de mostrarlos: en
            // `imprimir(caja.l, crecer(caja))` se ve la lista ya crecida. Mostrar cada valor al
            // evaluarlo la mostraría antes, así que un valor que se puede cambiar y no es el
            // último se guarda primero.
            let cambiable = |argumento: &Expresion| {
                !argumento.tipo.es_copia() && argumento.tipo != Tipo::Texto
            };
            let antes = &argumentos[..argumentos.len() - 1];
            if !antes.iter().any(cambiable) {
                let valores: Vec<String> = argumentos.iter().map(mostrable).collect();
                return format!("println!(\"{formato}\", {})", valores.join(", "));
            }
            let mut guardar = String::new();
            let mut valores = Vec::new();
            for (i, argumento) in argumentos.iter().enumerate() {
                let valor = match &argumento.forma {
                    FormaExpresion::Prestado(nombre) if !argumento.tipo.es_copia() => {
                        format!("{}.clone()", variable(nombre))
                    }
                    _ => expresion_rust(argumento),
                };
                let _ = write!(guardar, "let culebra_imprimir_{i} = {valor}; ");
                valores.push(mostrar_rust(&format!("culebra_imprimir_{i}"), &argumento.tipo));
            }
            format!("{{ {guardar}println!(\"{formato}\", {}) }}", valores.join(", "))
        }
        FormaExpresion::ATexto(valor) => match valor.tipo {
            Tipo::Texto => expresion_rust(valor),
            Tipo::Entero => format!("Rc::<str>::from(({}).to_string())", expresion_rust(valor)),
            _ => format!("Rc::<str>::from({})", mostrable(valor)),
        },
        FormaExpresion::AEntero(valor) => format!("culebra_a_entero({})", expresion_rust(valor)),
        FormaExpresion::ADecimal(valor) => format!("(({}) as f64)", expresion_rust(valor)),
        FormaExpresion::Longitud(valor) if valor.tipo == Tipo::Texto => {
            format!("(({}).chars().count() as i64)", prestado(valor))
        }
        FormaExpresion::Longitud(valor) if matches!(valor.tipo, Tipo::Diccionario(..)) => {
            format!("culebra_dicc_largo(&{})", prestado(valor))
        }
        FormaExpresion::Longitud(valor) if vista(valor).is_some() => {
            format!("({}.len() as i64)", vista(valor).unwrap_or_default())
        }
        FormaExpresion::Longitud(valor) => format!("culebra_largo(&{})", prestado(valor)),
        FormaExpresion::Diccionario(pares) => {
            let Tipo::Diccionario(clave, valor) = &expresion.tipo else {
                unreachable!("un diccionario siempre tiene tipo Diccionario");
            };
            let pares: Vec<String> = pares
                .iter()
                .map(|(c, v)| format!("({}, {})", expresion_rust(c), expresion_rust(v)))
                .collect();
            format!(
                "culebra_diccionario::<{}, {}>(vec![{}])",
                tipo_rust(clave),
                tipo_rust(valor),
                pares.join(", ")
            )
        }
        FormaExpresion::Comprension {
            elemento,
            variables,
            fuente,
            condicion,
        } => {
            let (apertura, cierre) = match &**fuente {
                Fuente::Coleccion(coleccion) => recorrido(variables, coleccion, 0, true),
                Fuente::Rango { inicio, fin, paso } => {
                    let numeros = match paso {
                        None => format!("{}..{}", expresion_rust(inicio), expresion_rust(fin)),
                        Some(paso) => format!(
                            "culebra_rango({}, {}, {})",
                            expresion_rust(inicio),
                            expresion_rust(fin),
                            expresion_rust(paso)
                        ),
                    };
                    (
                        format!("for mut {} in {numeros} {{", variable(&variables[0])),
                        "}".to_string(),
                    )
                }
            };
            let agregar = format!("culebra_r.push({});", expresion_rust(elemento));
            let cuerpo = match condicion {
                Some(condicion) => format!("if {} {{ {agregar} }}", expresion_rust(condicion)),
                None => agregar,
            };
            format!(
                "{{ let mut culebra_r: Vec<{}> = Vec::new(); {apertura} {cuerpo} {cierre} culebra_lista(culebra_r) }}",
                tipo_rust(&elemento.tipo)
            )
        }
        FormaExpresion::Ordenar {
            lista,
            clave,
            descendente,
        } => {
            let (parametro, cuerpo) = match clave {
                Some((parametro, cuerpo)) => (variable(parametro), expresion_rust(cuerpo)),
                None => ("culebra_x".to_string(), "culebra_x.clone()".to_string()),
            };
            format!(
                "{{ let culebra_l = &{}; let culebra_d = {}; let culebra_e = culebra_l.borrow().clone(); let mut culebra_k = Vec::new(); for {parametro} in culebra_e.iter() {{ let mut {parametro} = {parametro}.clone(); culebra_k.push({cuerpo}); }} culebra_reordenar(culebra_l, culebra_e, culebra_k, culebra_d); }}",
                prestado(lista),
                expresion_rust(descendente)
            )
        }
        FormaExpresion::Archivo {
            funcion,
            argumentos,
        } => format!("culebra_archivo_{funcion}(&{})", prestado(&argumentos[0])),
        FormaExpresion::Externa {
            modulo,
            funcion,
            argumentos,
        } => {
            // Los argumentos se convierten al tipo que pide el crate, que Rust infiere: un
            // Entero que no cabe (un negativo para un usize) es un error en español.
            let argumentos: Vec<String> = argumentos
                .iter()
                .map(|argumento| match argumento.tipo {
                    Tipo::Texto => format!("&*{}", prestado(argumento)),
                    Tipo::Entero => format!("culebra_a_rust({})", expresion_rust(argumento)),
                    Tipo::Decimal => format!("(({}) as _)", expresion_rust(argumento)),
                    _ => expresion_rust(argumento),
                })
                .collect();
            let llamada = format!("{modulo}::{funcion}({})", argumentos.join(", "));
            match &expresion.tipo {
                Tipo::Entero => format!("culebra_entero_de_rust({llamada})"),
                Tipo::Decimal => format!("(({llamada}) as f64)"),
                Tipo::Texto => format!("culebra_texto_de_rust({llamada})"),
                Tipo::Nada => format!("{{ let _ = {llamada}; }}"),
                _ => llamada,
            }
        }
        FormaExpresion::Unaria { operador, operando } => {
            let operando_rust = expresion_rust(operando);
            match (operador, &operando.tipo) {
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

/// El tipo de Rust del dato de una `Opción` (`indice` 0) o del valor o error de un
/// `Resultado` (`indice` 0 o 1).
fn tipo_interno(tipo: &Tipo, indice: usize) -> String {
    match (tipo, indice) {
        (Tipo::Opcion(valor), _) | (Tipo::Resultado(valor, _), 0) => tipo_rust(valor),
        (Tipo::Resultado(_, error), _) => tipo_rust(error),
        _ => unreachable!("solo una Opción o un Resultado tienen tipos internos"),
    }
}

fn metodo_rust(objeto: &Expresion, metodo: &str, argumentos_ir: &[Expresion]) -> String {
    let objeto_rust = if matches!(
        objeto.tipo,
        Tipo::Lista(_) | Tipo::Texto | Tipo::Diccionario(..)
    ) {
        prestado(objeto)
    } else {
        expresion_rust(objeto)
    };
    let argumentos: Vec<String> = argumentos_ir.iter().map(expresion_rust).collect();
    // Los argumentos que la función de apoyo recibe por referencia.
    let prestados: Vec<String> = argumentos_ir.iter().map(prestado).collect();
    match (&objeto.tipo, metodo, argumentos.as_slice()) {
        (Tipo::Diccionario(..), "obtener", [_]) => {
            return format!("culebra_dicc_obtener(&{objeto_rust}, &{})", prestados[0]);
        }
        (Tipo::Diccionario(..), "obtener", [_, otro]) => {
            return format!(
                "culebra_dicc_obtener_o(&{objeto_rust}, &{}, {otro})",
                prestados[0]
            );
        }
        (Tipo::Diccionario(..), "quitar", [_]) => {
            return format!("culebra_dicc_quitar(&{objeto_rust}, &{})", prestados[0]);
        }
        (Tipo::Diccionario(..), otro, _) => return format!("culebra_dicc_{otro}(&{objeto_rust})"),
        (Tipo::Lista(_), "tomar", [n]) => return format!("culebra_tomar(&{objeto_rust}, {n})"),
        _ => {}
    }
    match (&objeto.tipo, metodo) {
        (Tipo::Opcion(_), "es_algo") => return format!("({}).is_some()", prestado(objeto)),
        (Tipo::Opcion(_), "es_nada") => return format!("({}).is_none()", prestado(objeto)),
        (Tipo::Resultado(..), "es_ok") => return format!("({}).is_ok()", prestado(objeto)),
        (Tipo::Resultado(..), "es_error") => return format!("({}).is_err()", prestado(objeto)),
        (Tipo::Opcion(_), "valor") => return format!("culebra_valor_opcion({objeto_rust})"),
        (Tipo::Resultado(..), "valor") => {
            return format!("culebra_valor_resultado({objeto_rust})");
        }
        (Tipo::Opcion(_), _) => {
            return format!("culebra_opcion_o({objeto_rust}, {})", argumentos[0]);
        }
        (Tipo::Resultado(..), _) => {
            return format!("culebra_resultado_o({objeto_rust}, {})", argumentos[0]);
        }
        _ => {}
    }
    let funcion = match (&objeto.tipo, metodo, argumentos.len()) {
        (Tipo::Lista(_), "sacar", 1) => "culebra_sacar_en",
        (Tipo::Lista(_), "sacar", _) => "culebra_sacar",
        (Tipo::Lista(_), "posicion", _) => {
            return format!("culebra_posicion_de(&{objeto_rust}, &{})", prestados[0]);
        }
        (Tipo::Lista(_), "contar", _) => {
            return format!("culebra_contar(&{objeto_rust}, &{})", prestados[0]);
        }
        (Tipo::Lista(_), otro, _) => {
            return format!(
                "culebra_{otro}(&{objeto_rust}{})",
                argumentos
                    .iter()
                    .map(|a| format!(", {a}"))
                    .collect::<String>()
            );
        }
        (_, "separar", 1) => "culebra_separar_con",
        (_, "contar", _) => "culebra_contar_texto",
        (_, "unir", _) => "culebra_juntar",
        (_, otro, _) => {
            return format!(
                "culebra_{otro}(&{objeto_rust}{})",
                prestados
                    .iter()
                    .map(|a| format!(", &{a}"))
                    .collect::<String>()
            );
        }
    };
    let referencias: String = prestados.iter().map(|a| format!(", &{a}")).collect();
    let valores: String = argumentos.iter().map(|a| format!(", {a}")).collect();
    match funcion {
        "culebra_sacar_en" => format!("{funcion}(&{objeto_rust}{valores})"),
        _ => format!("{funcion}(&{objeto_rust}{referencias})"),
    }
}

fn binaria_rust(operador: OperadorBinario, izquierda: &Expresion, derecha: &Expresion) -> String {
    use OperadorBinario as O;
    // Las operaciones con valores compartidos (unir textos, comparar, buscar con `en`) solo
    // los leen: se prestan en lugar de contarse.
    let (a, b) = if izquierda.tipo.es_copia() && derecha.tipo.es_copia() {
        (expresion_rust(izquierda), expresion_rust(derecha))
    } else {
        (prestado(izquierda), prestado(derecha))
    };
    // Después de la revisión de tipos, los dos lados tienen el mismo tipo, salvo en `en`.
    match (operador, &izquierda.tipo) {
        (O::En, _) | (O::NoEn, _) => {
            let negar = if operador == O::NoEn { "!" } else { "" };
            if derecha.tipo == Tipo::Texto {
                format!("{negar}culebra_texto_en(&{a}, &{b})")
            } else if matches!(derecha.tipo, Tipo::Diccionario(..)) {
                format!("{negar}culebra_dicc_tiene(&{a}, &{b})")
            } else {
                format!("{negar}culebra_esta_en(&{a}, &{b})")
            }
        }
        (O::Suma, Tipo::Texto) => format!("culebra_unir(&{a}, &{b})"),
        (O::Suma, Tipo::Entero) => format!("culebra_sumar({a}, {b})"),
        (O::Resta, Tipo::Entero) => format!("culebra_restar({a}, {b})"),
        (O::Multiplicacion, Tipo::Entero) => format!("culebra_multiplicar({a}, {b})"),
        (O::DivisionEntera, Tipo::Entero) => format!("culebra_dividir_entero({a}, {b})"),
        (O::Residuo, Tipo::Entero) => format!("culebra_residuo({a}, {b})"),
        (O::Potencia, Tipo::Entero) => format!("culebra_potencia({a}, {b})"),
        (O::Potencia, _) => format!("culebra_potencia_decimal({a}, {b})"),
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

/// Una expresión en un lugar donde el código generado solo la lee por referencia: una
/// variable va sin copiar su `Rc`. Los lugares coinciden con
/// [`crate::propiedad::prestados`], que evita mover esa variable en la misma sentencia
/// mientras dura el préstamo.
fn prestado(expresion: &Expresion) -> String {
    match &expresion.forma {
        FormaExpresion::Variable(nombre) | FormaExpresion::Mover(nombre) => variable(nombre),
        _ => expresion_rust(expresion),
    }
}

/// Un argumento de una llamada. Si la función lo recibe prestado, va como referencia; un
/// parámetro que ya llegó prestado se pasa tal cual.
fn argumento_rust(argumento: &Expresion, referencia: bool) -> String {
    if !referencia {
        return expresion_rust(argumento);
    }
    match &argumento.forma {
        FormaExpresion::Prestado(nombre) => variable(nombre),
        _ => format!("&{}", prestado(argumento)),
    }
}

/// Una expresión de Rust que se puede mostrar con `{}` tal como Culebra muestra ese valor.
fn mostrable(expresion: &Expresion) -> String {
    mostrar_rust(&prestado(expresion), &expresion.tipo)
}

/// Como [`mostrable`], para un valor de Rust ya escrito.
fn mostrar_rust(rust: &str, tipo: &Tipo) -> String {
    let rust = rust.to_string();
    match tipo {
        Tipo::Entero | Tipo::Texto => rust,
        Tipo::Decimal => format!("culebra_decimal_a_texto({rust})"),
        Tipo::Booleano => format!("culebra_booleano_a_texto({rust})"),
        _ => format!("CulebraMostrar::mostrar(&{rust})"),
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
        let mut revisado = semantico::revisar(&programa).unwrap();
        crate::propiedad::prestar_parametros(&mut revisado);
        crate::propiedad::mover_ultimos_usos(&mut revisado);
        generar(&revisado, "prueba.clb")
    }

    fn en_principal(cuerpo: &str) -> String {
        rust(&format!("función principal():\n{cuerpo}"))
    }

    #[test]
    fn un_modulo_exporta_solo_las_funciones_con_tipos_de_python() {
        let fuente = "estructura Punto:\n    este: Decimal\n\nfunción doble(numeros: Lista[Entero]) -> Lista[Entero]:\n    regresa [n * 2 para n en numeros]\n\nfunción largo(t: Texto) -> Entero:\n    regresa longitud(t)\n\nfunción origen() -> Punto:\n    regresa Punto(0)\n";
        let programa = sintactico::analizar(&lexico::analizar(fuente).unwrap()).unwrap();
        let mut revisado = semantico::revisar_modulo(&programa).unwrap();
        crate::propiedad::prestar_parametros(&mut revisado);
        crate::propiedad::mover_ultimos_usos(&mut revisado);
        let (generado, avisos) = generar_modulo(&revisado, "prueba.clb", "prueba");
        assert!(generado.contains("#[pyo3(name = \"doble\")]"));
        // Un parámetro que la función solo lee se le pasa prestado.
        assert!(generado.contains("culebra_llamar(|| cul_largo(&t))"));
        assert!(generado.contains("#[pyo3(name = \"prueba\")]\nfn culebra_modulo"));
        assert!(!generado.contains("culebra_py_origen"));
        assert!(!generado.contains("fn main()"));
        assert_eq!(
            avisos,
            ["la función 'origen' no se exporta a Python porque usa Punto"]
        );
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
        assert!(generado.contains("if (&*a < &*Rc::<str>::from(\"y\")) {"));
    }

    #[test]
    fn la_ultima_lectura_mueve_y_las_de_solo_lectura_prestan() {
        let generado = en_principal(
            "    a = [1]\n    b = a\n    imprimir(longitud(b))\n    c = b\n    imprimir(c)\n",
        );
        // `a` no se vuelve a leer: se mueve. `b` se presta a longitud y luego se mueve.
        assert!(generado.contains("let mut b: CulebraLista<i64> = a;"));
        assert!(generado.contains("culebra_largo(&b)"));
        assert!(generado.contains("let mut c: CulebraLista<i64> = b;"));
    }

    #[test]
    fn una_funcion_que_solo_lee_recibe_prestado() {
        let fuente = "función total(l: Lista[Entero]) -> Entero:\n    suma = 0\n    para i en rango(longitud(l)):\n        suma += l[i]\n    regresa suma\nfunción principal():\n    numeros = [1, 2]\n    imprimir(total(numeros), total(numeros))\n";
        let generado = rust(fuente);
        assert!(generado.contains("fn cul_total(l: &CulebraLista<i64>) -> i64"));
        assert!(generado.contains("culebra_indice(&(*l), i)"));
        assert!(generado.contains("cul_total(&numeros), cul_total(&numeros)"));
    }

    #[test]
    fn un_parametro_que_se_guarda_se_recibe_por_valor() {
        let fuente = "función envolver(l: Lista[Entero]) -> Lista[Lista[Entero]]:\n    regresa [l]\nfunción principal():\n    imprimir(envolver([1]))\n";
        assert!(rust(fuente).contains("fn cul_envolver(mut l: CulebraLista<i64>)"));
    }

    #[test]
    fn dentro_de_un_ciclo_la_lectura_se_cuenta() {
        let generado = en_principal(
            "    a = [1]\n    para i en rango(3):\n        b = a\n        imprimir(b)\n",
        );
        assert!(generado.contains("let mut b: CulebraLista<i64> = a.clone();"));
    }

    #[test]
    fn no_se_mueve_lo_que_se_presta_en_la_misma_sentencia() {
        // `f` guarda sus parámetros, así que los recibe por valor.
        let fuente = "función f(t: Texto, u: Texto) -> Lista[Texto]:\n    regresa [t, u]\nfunción principal():\n    a = \"x\"\n    imprimir(f(a + \"y\", a))\n";
        let generado = rust(fuente);
        assert!(generado.contains(r#"cul_f(culebra_unir(&a, &Rc::<str>::from("y")), a.clone())"#));
    }
}
