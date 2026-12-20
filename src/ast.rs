//! El árbol del programa que produce el análisis sintáctico, tal como lo escribió el usuario.

use crate::error::Posicion;

#[derive(Debug, Clone, PartialEq)]
pub struct Programa {
    /// `importar geometria`: otros archivos `.clb` de la misma carpeta.
    pub importaciones: Vec<(String, Posicion)>,
    /// Lo llena quien carga los archivos: el nombre de cada módulo importado y el número de
    /// su archivo en `archivos`.
    pub modulos: Vec<(String, usize)>,
    /// Los nombres de los archivos del programa, el principal primero. Una posición de un
    /// archivo que no es el principal lleva su número en la línea (ver `error::LINEAS_POR_ARCHIVO`).
    pub archivos: Vec<String>,
    pub usos: Vec<Uso>,
    pub estructuras: Vec<Estructura>,
    pub enumeraciones: Vec<Enumeracion>,
    pub funciones: Vec<Funcion>,
    /// `LIMITE = 100` en el nivel superior: un valor fijo que se puede usar en todo el
    /// programa.
    pub constantes: Vec<Constante>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Constante {
    pub nombre: String,
    pub valor: Expresion,
    pub posicion: Posicion,
}

/// Los métodos de una estructura son funciones con este nombre: `Punto·distancia`. El
/// punto medio no se puede escribir en Culebra, así que no choca con ninguna función, y es
/// válido en los nombres de Rust y de Python.
pub const SEPARADOR_DE_METODO: char = '·';

pub fn nombre_de_metodo(estructura: &str, metodo: &str) -> String {
    format!("{estructura}{SEPARADOR_DE_METODO}{metodo}")
}

/// Cómo se muestra el nombre de una función en un mensaje: `Punto.distancia` para un método.
pub fn nombre_visible(funcion: &str) -> String {
    funcion.replace(SEPARADOR_DE_METODO, ".")
}

/// `usar es::archivo` trae un módulo de la biblioteca estándar. `usar rust::strsim "0.11"`
/// trae un crate de Rust, con las firmas de las funciones que el programa usa debajo.
#[derive(Debug, Clone, PartialEq)]
pub struct Uso {
    pub ruta: Vec<String>,
    pub version: Option<String>,
    pub funciones: Vec<FirmaExterna>,
    pub posicion: Posicion,
}

/// `función levenshtein(a: Texto, b: Texto) -> Entero` debajo de un `usar rust::...`: el
/// tipo de una función de un crate, que Culebra no puede leer del crate.
#[derive(Debug, Clone, PartialEq)]
pub struct FirmaExterna {
    pub nombre: String,
    pub parametros: Vec<Parametro>,
    pub retorno: Option<TipoEscrito>,
    pub posicion: Posicion,
}

/// `enumeración Nombre:` con sus variantes; cada variante puede llevar datos.
#[derive(Debug, Clone, PartialEq)]
pub struct Enumeracion {
    pub nombre: String,
    pub variantes: Vec<Variante>,
    pub posicion: Posicion,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Variante {
    pub nombre: String,
    pub campos: Vec<Parametro>,
    pub posicion: Posicion,
}

/// Un `caso` de `coincidir`.
#[derive(Debug, Clone, PartialEq)]
pub struct Caso {
    pub patron: Patron,
    pub cuerpo: Vec<Sentencia>,
    pub posicion: Posicion,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Patron {
    /// `caso _:` coincide con cualquier valor.
    Comodin,
    /// Un número, un texto o un Booleano.
    Literal(Expresion),
    /// `caso nada:`
    Nada,
    /// `caso Circulo(r):`, `caso algo(x):`, `caso ok(v):`. Cada enlace es un nombre o `_`.
    Variante {
        nombre: String,
        enlaces: Vec<Option<String>>,
    },
}

/// `estructura Nombre:` con sus campos, cada uno con su tipo.
#[derive(Debug, Clone, PartialEq)]
pub struct Estructura {
    pub nombre: String,
    pub campos: Vec<Parametro>,
    pub posicion: Posicion,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Funcion {
    pub nombre: String,
    pub parametros: Vec<Parametro>,
    pub retorno: Option<TipoEscrito>,
    pub cuerpo: Vec<Sentencia>,
    pub posicion: Posicion,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parametro {
    pub nombre: String,
    pub tipo: TipoEscrito,
    pub posicion: Posicion,
}

/// Un tipo tal como aparece en el código, por ejemplo `Entero` o `Lista[Texto]`.
#[derive(Debug, Clone, PartialEq)]
pub struct TipoEscrito {
    pub nombre: String,
    pub argumentos: Vec<TipoEscrito>,
    pub posicion: Posicion,
}

/// A dónde va el valor de una asignación.
#[derive(Debug, Clone, PartialEq)]
pub enum Destino {
    Variable(String),
    /// `lista[indice] = valor`
    Indice {
        objeto: Expresion,
        indice: Expresion,
    },
    /// `objeto.campo = valor`
    Campo {
        objeto: Expresion,
        campo: String,
    },
}

/// Un argumento de una llamada; `nombre` existe cuando se escribe `nombre = valor`.
#[derive(Debug, Clone, PartialEq)]
pub struct Argumento {
    pub nombre: Option<String>,
    pub valor: Expresion,
    pub posicion: Posicion,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Sentencia {
    Expresion(Expresion),
    /// `destino = valor`, o `destino += valor` cuando `operador` existe. `tipo` existe en
    /// `nombre: Tipo = valor`.
    Asignacion {
        destino: Box<Destino>,
        tipo: Option<TipoEscrito>,
        operador: Option<OperadorBinario>,
        valor: Expresion,
        posicion: Posicion,
    },
    /// `a, b = valor`: cada nombre recibe un elemento de una tupla.
    Desempacar {
        nombres: Vec<String>,
        valor: Expresion,
        posicion: Posicion,
    },
    /// `si` con sus `sino si` en `ramas`, y el `sino` final opcional.
    Si {
        ramas: Vec<(Expresion, Vec<Sentencia>)>,
        sino: Option<Vec<Sentencia>>,
        posicion: Posicion,
    },
    Mientras {
        condicion: Expresion,
        cuerpo: Vec<Sentencia>,
        posicion: Posicion,
    },
    /// `para x en coleccion` o, con dos variables, `para clave, valor en diccionario`.
    Para {
        variables: Vec<String>,
        iterable: Expresion,
        cuerpo: Vec<Sentencia>,
        /// `para ... en secuencia`: no se reparte entre hilos.
        en_secuencia: bool,
        posicion: Posicion,
    },
    Regresa {
        valor: Option<Expresion>,
        posicion: Posicion,
    },
    Romper(Posicion),
    Continuar(Posicion),
    Coincidir {
        valor: Expresion,
        casos: Vec<Caso>,
        posicion: Posicion,
    },
}

impl Sentencia {
    pub fn posicion(&self) -> Posicion {
        match self {
            Sentencia::Expresion(expresion) => expresion.posicion(),
            Sentencia::Asignacion { posicion, .. }
            | Sentencia::Desempacar { posicion, .. }
            | Sentencia::Si { posicion, .. }
            | Sentencia::Mientras { posicion, .. }
            | Sentencia::Para { posicion, .. }
            | Sentencia::Regresa { posicion, .. }
            | Sentencia::Coincidir { posicion, .. }
            | Sentencia::Romper(posicion)
            | Sentencia::Continuar(posicion) => *posicion,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expresion {
    Entero {
        valor: i64,
        posicion: Posicion,
    },
    Decimal {
        valor: f64,
        posicion: Posicion,
    },
    Texto {
        partes: Vec<ParteTexto>,
        posicion: Posicion,
    },
    Booleano {
        valor: bool,
        posicion: Posicion,
    },
    Variable {
        nombre: String,
        posicion: Posicion,
    },
    Llamada {
        nombre: String,
        argumentos: Vec<Argumento>,
        posicion: Posicion,
    },
    /// `objeto.nombre(argumentos)`
    Metodo {
        objeto: Box<Expresion>,
        nombre: String,
        argumentos: Vec<Argumento>,
        posicion: Posicion,
    },
    /// `objeto.nombre`
    Campo {
        objeto: Box<Expresion>,
        nombre: String,
        posicion: Posicion,
    },
    /// `objeto[indice]`
    Indice {
        objeto: Box<Expresion>,
        indice: Box<Expresion>,
        posicion: Posicion,
    },
    /// `[a, b, c]`
    Lista {
        elementos: Vec<Expresion>,
        posicion: Posicion,
    },
    /// `(a, b)`, o `a, b` después de `=` o de `regresa`.
    Tupla {
        elementos: Vec<Expresion>,
        posicion: Posicion,
    },
    /// `{clave: valor, ...}`
    Diccionario {
        pares: Vec<(Expresion, Expresion)>,
        posicion: Posicion,
    },
    /// `[elemento para x en coleccion si condicion]`
    Comprension {
        elemento: Box<Expresion>,
        variables: Vec<String>,
        coleccion: Box<Expresion>,
        condicion: Option<Box<Expresion>>,
        posicion: Posicion,
    },
    /// Una función anónima: `x => x * 2`, `(a, b) => a + b` o `() => 0`.
    Funcion {
        parametros: Vec<String>,
        cuerpo: Box<Expresion>,
        posicion: Posicion,
    },
    /// `nada`: una `Opción` sin valor.
    Nada {
        posicion: Posicion,
    },
    /// `valor?`: si es un error (o `nada`), la función lo regresa en ese momento.
    Probar {
        valor: Box<Expresion>,
        posicion: Posicion,
    },
    /// Un tipo con argumentos usado como constructor: `Lista[Entero]()`.
    Construir {
        tipo: TipoEscrito,
        argumentos: Vec<Argumento>,
        posicion: Posicion,
    },
    Binaria {
        operador: OperadorBinario,
        izquierda: Box<Expresion>,
        derecha: Box<Expresion>,
        posicion: Posicion,
    },
    Unaria {
        operador: OperadorUnario,
        operando: Box<Expresion>,
        posicion: Posicion,
    },
}

impl Expresion {
    pub fn posicion(&self) -> Posicion {
        match self {
            Expresion::Entero { posicion, .. }
            | Expresion::Decimal { posicion, .. }
            | Expresion::Texto { posicion, .. }
            | Expresion::Booleano { posicion, .. }
            | Expresion::Variable { posicion, .. }
            | Expresion::Llamada { posicion, .. }
            | Expresion::Metodo { posicion, .. }
            | Expresion::Campo { posicion, .. }
            | Expresion::Indice { posicion, .. }
            | Expresion::Lista { posicion, .. }
            | Expresion::Tupla { posicion, .. }
            | Expresion::Construir { posicion, .. }
            | Expresion::Nada { posicion }
            | Expresion::Diccionario { posicion, .. }
            | Expresion::Comprension { posicion, .. }
            | Expresion::Funcion { posicion, .. }
            | Expresion::Probar { posicion, .. }
            | Expresion::Binaria { posicion, .. }
            | Expresion::Unaria { posicion, .. } => *posicion,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ParteTexto {
    Literal(String),
    Expresion(Expresion),
    /// `{x:.2f}`: una expresión con formato, como en Python. La posición es la del formato.
    Formateada(Expresion, String, Posicion),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperadorBinario {
    Suma,
    Resta,
    Multiplicacion,
    Division,
    DivisionEntera,
    Residuo,
    Potencia,
    Igual,
    Distinto,
    Menor,
    MenorIgual,
    Mayor,
    MayorIgual,
    Y,
    O,
    /// `x en coleccion`
    En,
    /// `x no en coleccion`
    NoEn,
}

impl OperadorBinario {
    pub fn simbolo(self) -> &'static str {
        match self {
            OperadorBinario::Suma => "+",
            OperadorBinario::Resta => "-",
            OperadorBinario::Multiplicacion => "*",
            OperadorBinario::Division => "/",
            OperadorBinario::DivisionEntera => "//",
            OperadorBinario::Residuo => "%",
            OperadorBinario::Potencia => "**",
            OperadorBinario::Igual => "==",
            OperadorBinario::Distinto => "!=",
            OperadorBinario::Menor => "<",
            OperadorBinario::MenorIgual => "<=",
            OperadorBinario::Mayor => ">",
            OperadorBinario::MayorIgual => ">=",
            OperadorBinario::Y => "y",
            OperadorBinario::O => "o",
            OperadorBinario::En => "en",
            OperadorBinario::NoEn => "no en",
        }
    }

    pub fn es_comparacion(self) -> bool {
        matches!(
            self,
            OperadorBinario::Igual
                | OperadorBinario::Distinto
                | OperadorBinario::Menor
                | OperadorBinario::MenorIgual
                | OperadorBinario::Mayor
                | OperadorBinario::MayorIgual
                | OperadorBinario::En
                | OperadorBinario::NoEn
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperadorUnario {
    Negativo,
    No,
}
