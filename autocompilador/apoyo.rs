// Apoyo del código que genera el autocompilador (autocompilador/culebra.clb).
//
// El autocompilador no revisa tipos: confía en que el programa ya pasó por el compilador
// principal y deja que Rust deduzca los tipos. Por eso las operaciones de Culebra son
// rasgos genéricos (sumar un Entero con un Decimal, indexar una lista o un texto...).
#![allow(non_snake_case, non_camel_case_types, dead_code, unused_mut, unused_variables, unused_parens,
         unused_assignments, unreachable_code, uncommon_codepoints, while_true)]

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

type CulLista<T> = Rc<RefCell<Vec<T>>>;

struct CulDiccionario<K, V> {
    pares: Vec<(K, V)>,
    indice: HashMap<K, usize>,
}

type CulDicc<K, V> = Rc<RefCell<CulDiccionario<K, V>>>;

fn cul_falla(mensaje: &str) -> ! {
    panic!("{}", mensaje)
}

fn cul_texto(texto: &str) -> Rc<str> {
    Rc::from(texto)
}

fn cul_lista<T>(elementos: Vec<T>) -> CulLista<T> {
    Rc::new(RefCell::new(elementos))
}

fn cul_dicc<K: Eq + Hash + Clone, V>(pares: Vec<(K, V)>) -> CulDicc<K, V> {
    let mut diccionario = CulDiccionario { pares: Vec::new(), indice: HashMap::new() };
    for (clave, valor) in pares {
        cul_dicc_poner(&mut diccionario, clave, valor);
    }
    Rc::new(RefCell::new(diccionario))
}

fn cul_dicc_poner<K: Eq + Hash + Clone, V>(d: &mut CulDiccionario<K, V>, clave: K, valor: V) {
    match d.indice.get(&clave) {
        Some(&i) => d.pares[i].1 = valor,
        None => {
            d.indice.insert(clave.clone(), d.pares.len());
            d.pares.push((clave, valor));
        }
    }
}

fn cul_posicion(indice: i64, largo: usize, de_que: &str, unidad: &str) -> usize {
    let real = if indice < 0 { indice.checked_add(largo as i64) } else { Some(indice) };
    match real {
        Some(real) if real >= 0 && (real as usize) < largo => real as usize,
        _ => cul_falla(&format!(
            "el índice {indice} está fuera {de_que}, que tiene {largo} {unidad}{}",
            if largo == 1 { "" } else { "s" }
        )),
    }
}

// ---- Números ----

trait CulNumero: Copy {
    fn decimal(self) -> f64;
}
impl CulNumero for i64 {
    fn decimal(self) -> f64 {
        self as f64
    }
}
impl CulNumero for f64 {
    fn decimal(self) -> f64 {
        self
    }
}

trait CulAritmetica<B> {
    type Salida;
    fn suma(self, b: B) -> Self::Salida;
    fn resta(self, b: B) -> Self::Salida;
    fn mult(self, b: B) -> Self::Salida;
    fn divent(self, b: B) -> Self::Salida;
    fn modulo(self, b: B) -> Self::Salida;
}

impl CulAritmetica<i64> for i64 {
    type Salida = i64;
    fn suma(self, b: i64) -> i64 {
        self.checked_add(b).unwrap_or_else(|| cul_falla("una suma dio un resultado que no cabe en un Entero"))
    }
    fn resta(self, b: i64) -> i64 {
        self.checked_sub(b).unwrap_or_else(|| cul_falla("una resta dio un resultado que no cabe en un Entero"))
    }
    fn mult(self, b: i64) -> i64 {
        self.checked_mul(b)
            .unwrap_or_else(|| cul_falla("una multiplicación dio un resultado que no cabe en un Entero"))
    }
    fn divent(self, b: i64) -> i64 {
        if b == 0 {
            cul_falla("división entre cero");
        }
        let cociente = self
            .checked_div(b)
            .unwrap_or_else(|| cul_falla("una división dio un resultado que no cabe en un Entero"));
        if self % b != 0 && ((self < 0) != (b < 0)) { cociente - 1 } else { cociente }
    }
    fn modulo(self, b: i64) -> i64 {
        if b == 0 {
            cul_falla("división entre cero");
        }
        let residuo = self.wrapping_rem(b);
        if residuo != 0 && ((residuo < 0) != (b < 0)) { residuo + b } else { residuo }
    }
}

fn cul_divmod_decimal(a: f64, b: f64) -> (f64, f64) {
    if b == 0.0 {
        cul_falla("división entre cero");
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
    let mut piso = cociente.floor();
    if cociente != 0.0 {
        if cociente - piso > 0.5 {
            piso += 1.0;
        }
    } else {
        piso = 0.0_f64.copysign(a / b);
    }
    (piso, residuo)
}

macro_rules! aritmetica_decimal {
    ($a:ty, $b:ty) => {
        impl CulAritmetica<$b> for $a {
            type Salida = f64;
            fn suma(self, b: $b) -> f64 {
                self.decimal() + b.decimal()
            }
            fn resta(self, b: $b) -> f64 {
                self.decimal() - b.decimal()
            }
            fn mult(self, b: $b) -> f64 {
                self.decimal() * b.decimal()
            }
            fn divent(self, b: $b) -> f64 {
                cul_divmod_decimal(self.decimal(), b.decimal()).0
            }
            fn modulo(self, b: $b) -> f64 {
                cul_divmod_decimal(self.decimal(), b.decimal()).1
            }
        }
    };
}
aritmetica_decimal!(i64, f64);
aritmetica_decimal!(f64, i64);
aritmetica_decimal!(f64, f64);

/// `+`, que suma números y también une textos.
trait CulSumable<B> {
    type Salida;
    fn sumar(self, b: B) -> Self::Salida;
}
macro_rules! sumable {
    ($a:ty, $b:ty) => {
        impl CulSumable<$b> for $a {
            type Salida = <$a as CulAritmetica<$b>>::Salida;
            fn sumar(self, b: $b) -> Self::Salida {
                self.suma(b)
            }
        }
    };
}
sumable!(i64, i64);
sumable!(i64, f64);
sumable!(f64, i64);
sumable!(f64, f64);
impl CulSumable<Rc<str>> for Rc<str> {
    type Salida = Rc<str>;
    fn sumar(self, b: Rc<str>) -> Rc<str> {
        cul_unir(self, b)
    }
}

fn cul_suma<A: CulSumable<B>, B>(a: A, b: B) -> A::Salida {
    a.sumar(b)
}

/// `+` entre textos, que no es aritmética.
fn cul_unir(a: Rc<str>, b: Rc<str>) -> Rc<str> {
    let mut unido = String::with_capacity(a.len() + b.len());
    unido.push_str(&a);
    unido.push_str(&b);
    Rc::from(unido)
}

fn cul_resta<A: CulAritmetica<B>, B>(a: A, b: B) -> A::Salida {
    a.resta(b)
}
fn cul_mult<A: CulAritmetica<B>, B>(a: A, b: B) -> A::Salida {
    a.mult(b)
}
fn cul_divent<A: CulAritmetica<B>, B>(a: A, b: B) -> A::Salida {
    a.divent(b)
}
fn cul_mod<A: CulAritmetica<B>, B>(a: A, b: B) -> A::Salida {
    a.modulo(b)
}
fn cul_div<A: CulNumero, B: CulNumero>(a: A, b: B) -> f64 {
    if b.decimal() == 0.0 {
        cul_falla("división entre cero");
    }
    a.decimal() / b.decimal()
}

trait CulNegar {
    fn negar(self) -> Self;
}
impl CulNegar for i64 {
    fn negar(self) -> i64 {
        self.checked_neg()
            .unwrap_or_else(|| cul_falla("cambiar el signo dio un resultado que no cabe en un Entero"))
    }
}
impl CulNegar for f64 {
    fn negar(self) -> f64 {
        -self
    }
}
fn cul_negar<A: CulNegar>(a: A) -> A {
    a.negar()
}

// ---- Comparaciones ----

trait CulComparar<B> {
    fn comparar(&self, b: &B) -> Ordering;
    fn igual(&self, b: &B) -> bool {
        self.comparar(b) == Ordering::Equal
    }
}
macro_rules! comparar_numeros {
    ($a:ty, $b:ty) => {
        impl CulComparar<$b> for $a {
            fn comparar(&self, b: &$b) -> Ordering {
                self.decimal().partial_cmp(&b.decimal()).unwrap_or(Ordering::Equal)
            }
        }
    };
}
impl CulComparar<i64> for i64 {
    fn comparar(&self, b: &i64) -> Ordering {
        self.cmp(b)
    }
}
comparar_numeros!(i64, f64);
comparar_numeros!(f64, i64);
comparar_numeros!(f64, f64);
impl CulComparar<Rc<str>> for Rc<str> {
    fn comparar(&self, b: &Rc<str>) -> Ordering {
        self.cmp(b)
    }
}
impl CulComparar<bool> for bool {
    fn comparar(&self, b: &bool) -> Ordering {
        self.cmp(b)
    }
}
impl<T: CulComparar<T>> CulComparar<CulLista<T>> for CulLista<T> {
    fn comparar(&self, b: &CulLista<T>) -> Ordering {
        let (a, b) = (self.borrow(), b.borrow());
        for (x, y) in a.iter().zip(b.iter()) {
            let orden = x.comparar(y);
            if orden != Ordering::Equal {
                return orden;
            }
        }
        a.len().cmp(&b.len())
    }
}

fn cul_igual<A: CulComparar<B>, B>(a: &A, b: &B) -> bool {
    a.igual(b)
}
fn cul_menor<A: CulComparar<B>, B>(a: &A, b: &B) -> bool {
    a.comparar(b) == Ordering::Less
}
fn cul_menor_igual<A: CulComparar<B>, B>(a: &A, b: &B) -> bool {
    a.comparar(b) != Ordering::Greater
}
fn cul_mayor<A: CulComparar<B>, B>(a: &A, b: &B) -> bool {
    a.comparar(b) == Ordering::Greater
}
fn cul_mayor_igual<A: CulComparar<B>, B>(a: &A, b: &B) -> bool {
    a.comparar(b) != Ordering::Less
}

// ---- Mostrar ----

fn cul_decimal_a_texto(x: f64) -> String {
    if x.is_nan() {
        return "nan".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf".to_string() } else { "-inf".to_string() };
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0.0".to_string() } else { "0.0".to_string() };
    }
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

trait CulMostrar {
    fn mostrar(&self) -> String;
    fn repr(&self) -> String {
        self.mostrar()
    }
}
impl CulMostrar for i64 {
    fn mostrar(&self) -> String {
        self.to_string()
    }
}
impl CulMostrar for f64 {
    fn mostrar(&self) -> String {
        cul_decimal_a_texto(*self)
    }
}
impl CulMostrar for bool {
    fn mostrar(&self) -> String {
        if *self { "verdadero" } else { "falso" }.to_string()
    }
}
impl CulMostrar for Rc<str> {
    fn mostrar(&self) -> String {
        self.to_string()
    }
    fn repr(&self) -> String {
        let comilla = if self.contains('\'') && !self.contains('"') { '"' } else { '\'' };
        let mut texto = String::new();
        texto.push(comilla);
        for c in self.chars() {
            match c {
                '\\' => texto.push_str("\\\\"),
                '\n' => texto.push_str("\\n"),
                '\t' => texto.push_str("\\t"),
                c if c == comilla => {
                    texto.push('\\');
                    texto.push(c);
                }
                c => texto.push(c),
            }
        }
        texto.push(comilla);
        texto
    }
}
impl<T: CulMostrar> CulMostrar for CulLista<T> {
    fn mostrar(&self) -> String {
        let partes: Vec<String> = self.borrow().iter().map(|e| e.repr()).collect();
        format!("[{}]", partes.join(", "))
    }
}
impl<K: CulMostrar, V: CulMostrar> CulMostrar for CulDicc<K, V> {
    fn mostrar(&self) -> String {
        let partes: Vec<String> =
            self.borrow().pares.iter().map(|(k, v)| format!("{}: {}", k.repr(), v.repr())).collect();
        format!("{{{}}}", partes.join(", "))
    }
}

fn cul_mostrar<T: CulMostrar>(valor: &T) -> String {
    valor.mostrar()
}

fn cul_imprimir(partes: Vec<String>) {
    println!("{}", partes.join(" "));
}

// ---- Conversiones ----

trait CulAEntero {
    fn entero(&self) -> i64;
}
impl CulAEntero for i64 {
    fn entero(&self) -> i64 {
        *self
    }
}
impl CulAEntero for f64 {
    fn entero(&self) -> i64 {
        if !self.is_finite() || self.trunc().abs() >= 9.3e18 {
            cul_falla("este Decimal no cabe en un Entero");
        }
        self.trunc() as i64
    }
}
impl CulAEntero for bool {
    fn entero(&self) -> i64 {
        *self as i64
    }
}
impl CulAEntero for Rc<str> {
    fn entero(&self) -> i64 {
        self.trim()
            .replace('_', "")
            .parse()
            .unwrap_or_else(|_| cul_falla(&format!("no puedo convertir {} en Entero", self.repr())))
    }
}
fn cul_entero<T: CulAEntero>(valor: &T) -> i64 {
    valor.entero()
}

trait CulADecimal {
    fn a_decimal(&self) -> f64;
}
impl CulADecimal for i64 {
    fn a_decimal(&self) -> f64 {
        *self as f64
    }
}
impl CulADecimal for f64 {
    fn a_decimal(&self) -> f64 {
        *self
    }
}
impl CulADecimal for Rc<str> {
    fn a_decimal(&self) -> f64 {
        self.trim()
            .parse()
            .unwrap_or_else(|_| cul_falla(&format!("no puedo convertir {} en Decimal", self.repr())))
    }
}
fn cul_decimal<T: CulADecimal>(valor: &T) -> f64 {
    valor.a_decimal()
}

fn cul_texto_de<T: CulMostrar>(valor: &T) -> Rc<str> {
    Rc::from(valor.mostrar())
}

// ---- Colecciones ----

trait CulLargo {
    fn largo(&self) -> i64;
}
impl<T> CulLargo for CulLista<T> {
    fn largo(&self) -> i64 {
        self.borrow().len() as i64
    }
}
impl<K, V> CulLargo for CulDicc<K, V> {
    fn largo(&self) -> i64 {
        self.borrow().pares.len() as i64
    }
}
impl CulLargo for Rc<str> {
    fn largo(&self) -> i64 {
        self.chars().count() as i64
    }
}
fn cul_largo<T: CulLargo>(valor: &T) -> i64 {
    valor.largo()
}

trait CulIndice<I> {
    type Elemento;
    fn en(&self, indice: I) -> Self::Elemento;
}
impl<T: Clone> CulIndice<i64> for CulLista<T> {
    type Elemento = T;
    fn en(&self, indice: i64) -> T {
        let elementos = self.borrow();
        elementos[cul_posicion(indice, elementos.len(), "de la lista", "elemento")].clone()
    }
}
impl CulIndice<i64> for Rc<str> {
    type Elemento = Rc<str>;
    fn en(&self, indice: i64) -> Rc<str> {
        let largo = self.chars().count();
        let posicion = cul_posicion(indice, largo, "del texto", "letra");
        Rc::from(self.chars().nth(posicion).unwrap().to_string())
    }
}
impl<K: Eq + Hash + CulMostrar, V: Clone> CulIndice<K> for CulDicc<K, V> {
    type Elemento = V;
    fn en(&self, clave: K) -> V {
        let d = self.borrow();
        match d.indice.get(&clave) {
            Some(&i) => d.pares[i].1.clone(),
            None => cul_falla(&format!("la clave {} no está en el diccionario", clave.repr())),
        }
    }
}
fn cul_indice<C: CulIndice<I>, I>(coleccion: &C, indice: I) -> C::Elemento {
    coleccion.en(indice)
}

trait CulPoner<I, V> {
    fn poner(&self, indice: I, valor: V);
}
impl<T> CulPoner<i64, T> for CulLista<T> {
    fn poner(&self, indice: i64, valor: T) {
        let mut elementos = self.borrow_mut();
        let posicion = cul_posicion(indice, elementos.len(), "de la lista", "elemento");
        elementos[posicion] = valor;
    }
}
impl<K: Eq + Hash + Clone, V> CulPoner<K, V> for CulDicc<K, V> {
    fn poner(&self, clave: K, valor: V) {
        cul_dicc_poner(&mut self.borrow_mut(), clave, valor);
    }
}
fn cul_poner<C: CulPoner<I, V>, I, V>(coleccion: &C, indice: I, valor: V) {
    coleccion.poner(indice, valor)
}

trait CulContiene<E> {
    fn contiene(&self, elemento: &E) -> bool;
}
impl<T: CulComparar<T>> CulContiene<T> for CulLista<T> {
    fn contiene(&self, elemento: &T) -> bool {
        self.borrow().iter().any(|x| x.igual(elemento))
    }
}
impl<K: Eq + Hash, V> CulContiene<K> for CulDicc<K, V> {
    fn contiene(&self, clave: &K) -> bool {
        self.borrow().indice.contains_key(clave)
    }
}
impl CulContiene<Rc<str>> for Rc<str> {
    fn contiene(&self, parte: &Rc<str>) -> bool {
        self.contains(&**parte)
    }
}
fn cul_contiene<C: CulContiene<E>, E>(coleccion: &C, elemento: &E) -> bool {
    coleccion.contiene(elemento)
}

/// Lo que recorre un `para`: una lista se recorre viva (si crece, el ciclo lo ve, como en
/// Python); un texto o un diccionario, como una lista nueva de letras o de claves. Un
/// diccionario que cambia de tamaño mientras se recorre es un error, como en Python.
trait CulRecorrible {
    type Elemento;
    fn recorrible(&self) -> CulLista<Self::Elemento>;
    fn sigue(&self, elementos: &CulLista<Self::Elemento>, i: i64) -> bool {
        i < elementos.borrow().len() as i64
    }
}
impl<T> CulRecorrible for CulLista<T> {
    type Elemento = T;
    fn recorrible(&self) -> CulLista<T> {
        self.clone()
    }
}
impl CulRecorrible for Rc<str> {
    type Elemento = Rc<str>;
    fn recorrible(&self) -> CulLista<Rc<str>> {
        cul_lista(self.chars().map(|c| Rc::from(c.to_string())).collect())
    }
}
impl<K: Clone, V> CulRecorrible for CulDicc<K, V> {
    type Elemento = K;
    fn recorrible(&self) -> CulLista<K> {
        cul_lista(self.borrow().pares.iter().map(|(k, _)| k.clone()).collect())
    }
    fn sigue(&self, claves: &CulLista<K>, i: i64) -> bool {
        if self.borrow().pares.len() != claves.borrow().len() {
            cul_falla("el diccionario cambió de tamaño mientras se recorría");
        }
        i < claves.borrow().len() as i64
    }
}
fn cul_recorrible<C: CulRecorrible>(coleccion: &C) -> CulLista<C::Elemento> {
    coleccion.recorrible()
}
fn cul_sigue<C: CulRecorrible>(coleccion: &C, elementos: &CulLista<C::Elemento>, i: i64) -> bool {
    coleccion.sigue(elementos, i)
}

// ---- Métodos. El nombre lleva el número de argumentos, porque Rust no sobrecarga. ----

trait CulMetodosLista<T> {
    fn agregar_1(&self, valor: T);
    fn sacar_0(&self) -> T;
    fn insertar_2(&self, posicion: i64, valor: T);
    fn invertir_0(&self);
    fn limpiar_0(&self);
    fn copiar_0(&self) -> CulLista<T>;
}
impl<T: Clone> CulMetodosLista<T> for CulLista<T> {
    fn agregar_1(&self, valor: T) {
        self.borrow_mut().push(valor);
    }
    fn sacar_0(&self) -> T {
        self.borrow_mut().pop().unwrap_or_else(|| cul_falla("no se puede sacar un elemento de una lista vacía"))
    }
    fn insertar_2(&self, posicion: i64, valor: T) {
        let mut elementos = self.borrow_mut();
        let largo = elementos.len() as i64;
        let real = if posicion < 0 { (posicion + largo).max(0) } else { posicion.min(largo) };
        elementos.insert(real as usize, valor);
    }
    fn invertir_0(&self) {
        self.borrow_mut().reverse();
    }
    fn limpiar_0(&self) {
        self.borrow_mut().clear();
    }
    fn copiar_0(&self) -> CulLista<T> {
        cul_lista(self.borrow().clone())
    }
}

trait CulMetodosTexto {
    fn minusculas_0(&self) -> Rc<str>;
    fn mayusculas_0(&self) -> Rc<str>;
    fn recortar_0(&self) -> Rc<str>;
    fn separar_0(&self) -> CulLista<Rc<str>>;
    fn separar_1(&self, separador: Rc<str>) -> CulLista<Rc<str>>;
    fn reemplazar_2(&self, viejo: Rc<str>, nuevo: Rc<str>) -> Rc<str>;
    fn empieza_con_1(&self, prefijo: Rc<str>) -> bool;
    fn termina_con_1(&self, sufijo: Rc<str>) -> bool;
    fn buscar_1(&self, parte: Rc<str>) -> i64;
    fn contar_1(&self, parte: Rc<str>) -> i64;
    fn unir_1(&self, partes: CulLista<Rc<str>>) -> Rc<str>;
}
impl CulMetodosTexto for Rc<str> {
    fn minusculas_0(&self) -> Rc<str> {
        Rc::from(self.to_lowercase())
    }
    fn mayusculas_0(&self) -> Rc<str> {
        Rc::from(self.to_uppercase())
    }
    fn recortar_0(&self) -> Rc<str> {
        Rc::from(self.trim())
    }
    fn separar_0(&self) -> CulLista<Rc<str>> {
        cul_lista(self.split_whitespace().map(Rc::from).collect())
    }
    fn separar_1(&self, separador: Rc<str>) -> CulLista<Rc<str>> {
        if separador.is_empty() {
            cul_falla("el separador no puede ser un texto vacío");
        }
        cul_lista(self.split(&*separador).map(Rc::from).collect())
    }
    fn reemplazar_2(&self, viejo: Rc<str>, nuevo: Rc<str>) -> Rc<str> {
        Rc::from(self.replace(&*viejo, &nuevo))
    }
    fn empieza_con_1(&self, prefijo: Rc<str>) -> bool {
        self.starts_with(&*prefijo)
    }
    fn termina_con_1(&self, sufijo: Rc<str>) -> bool {
        self.ends_with(&*sufijo)
    }
    fn buscar_1(&self, parte: Rc<str>) -> i64 {
        match self.find(&*parte) {
            Some(bytes) => self[..bytes].chars().count() as i64,
            None => -1,
        }
    }
    fn contar_1(&self, parte: Rc<str>) -> i64 {
        self.matches(&*parte).count() as i64
    }
    fn unir_1(&self, partes: CulLista<Rc<str>>) -> Rc<str> {
        let partes: Vec<String> = partes.borrow().iter().map(|p| p.to_string()).collect();
        Rc::from(partes.join(self))
    }
}

trait CulMetodosDicc<K, V> {
    fn obtener_2(&self, clave: K, defecto: V) -> V;
    fn claves_0(&self) -> CulLista<K>;
    fn valores_0(&self) -> CulLista<V>;
}
impl<K: Eq + Hash + Clone, V: Clone> CulMetodosDicc<K, V> for CulDicc<K, V> {
    fn obtener_2(&self, clave: K, defecto: V) -> V {
        let d = self.borrow();
        match d.indice.get(&clave) {
            Some(&i) => d.pares[i].1.clone(),
            None => defecto,
        }
    }
    fn claves_0(&self) -> CulLista<K> {
        cul_lista(self.borrow().pares.iter().map(|(k, _)| k.clone()).collect())
    }
    fn valores_0(&self) -> CulLista<V> {
        cul_lista(self.borrow().pares.iter().map(|(_, v)| v.clone()).collect())
    }
}

/// Lee un campo de una estructura y suelta el préstamo antes de regresar, para que la misma
/// sentencia pueda volver a tomarla.
fn cul_leer<T, R>(objeto: &Rc<RefCell<T>>, leer: impl FnOnce(&T) -> R) -> R {
    leer(&objeto.borrow())
}

// ---- Módulos ----

fn cul_archivo_leer(ruta: Rc<str>) -> Rc<str> {
    match std::fs::read_to_string(&*ruta) {
        Ok(contenido) => Rc::from(contenido),
        Err(error) => {
            let motivo = match error.kind() {
                std::io::ErrorKind::NotFound => "no existe".to_string(),
                std::io::ErrorKind::PermissionDenied => "no tengo permiso para leerlo".to_string(),
                std::io::ErrorKind::InvalidData => "no es texto UTF-8".to_string(),
                _ => error.to_string(),
            };
            cul_falla(&format!("no pude leer el archivo '{ruta}': {motivo}"))
        }
    }
}

fn cul_archivo_lineas(ruta: Rc<str>) -> CulLista<Rc<str>> {
    let contenido = cul_archivo_leer(ruta);
    cul_lista(contenido.lines().map(Rc::from).collect())
}

fn cul_argumentos() -> CulLista<Rc<str>> {
    cul_lista(std::env::args().skip(1).map(|a| Rc::from(a.as_str())).collect())
}

fn cul_principal(principal: fn()) {
    std::panic::set_hook(Box::new(|informacion| {
        let mensaje = informacion
            .payload()
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| informacion.payload().downcast_ref::<&str>().copied())
            .unwrap_or("error desconocido");
        eprintln!("error al ejecutar el programa: {mensaje}");
    }));
    principal();
}

// ---- Lo que sigue lo generó el autocompilador ----
