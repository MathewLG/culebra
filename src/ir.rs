//! Representación intermedia: el programa después de revisar nombres y tipos.
//!
//! A diferencia del árbol de [`crate::ast`], aquí cada expresión conoce su tipo, las
//! asignaciones ya distinguen entre crear una variable y cambiarla, y las conversiones
//! implícitas (un `Entero` usado donde se espera un `Decimal`) están escritas de forma explícita.

use crate::ast::{OperadorBinario, OperadorUnario};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Entero,
    Decimal,
    Texto,
    Booleano,
    /// Lo que regresa una función que no regresa nada.
    Nada,
}

impl Tipo {
    pub fn nombre(self) -> &'static str {
        match self {
            Tipo::Entero => "Entero",
            Tipo::Decimal => "Decimal",
            Tipo::Texto => "Texto",
            Tipo::Booleano => "Booleano",
            Tipo::Nada => "Nada",
        }
    }

    pub fn es_numero(self) -> bool {
        matches!(self, Tipo::Entero | Tipo::Decimal)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Programa {
    pub funciones: Vec<Funcion>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Funcion {
    pub nombre: String,
    pub parametros: Vec<(String, Tipo)>,
    pub retorno: Tipo,
    pub cuerpo: Vec<Sentencia>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sentencia {
    /// La línea del archivo `.clb`, para los comentarios del código generado.
    pub linea: usize,
    pub forma: FormaSentencia,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FormaSentencia {
    Expresion(Expresion),
    Declarar {
        nombre: String,
        tipo: Tipo,
        valor: Expresion,
    },
    Asignar {
        nombre: String,
        valor: Expresion,
    },
    Si {
        ramas: Vec<(Expresion, Vec<Sentencia>)>,
        sino: Option<Vec<Sentencia>>,
    },
    Mientras {
        condicion: Expresion,
        cuerpo: Vec<Sentencia>,
    },
    /// `para variable en rango(inicio, fin, paso)`, con la misma semántica que en Python.
    Para {
        variable: String,
        inicio: Expresion,
        fin: Expresion,
        paso: Option<Expresion>,
        cuerpo: Vec<Sentencia>,
    },
    Regresa(Option<Expresion>),
    Romper,
    Continuar,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expresion {
    pub tipo: Tipo,
    pub forma: FormaExpresion,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FormaExpresion {
    Entero(i64),
    Decimal(f64),
    Texto(Vec<Parte>),
    Booleano(bool),
    Variable(String),
    Llamada {
        nombre: String,
        argumentos: Vec<Expresion>,
    },
    Imprimir(Vec<Expresion>),
    /// `texto(x)` o la conversión de una expresión dentro de un texto con llaves.
    ATexto(Box<Expresion>),
    /// `entero(x)` con un `Decimal`: corta los decimales.
    AEntero(Box<Expresion>),
    /// Un `Entero` que se usa como `Decimal`, explícito con `decimal(x)` o implícito.
    ADecimal(Box<Expresion>),
    Longitud(Box<Expresion>),
    Binaria {
        operador: OperadorBinario,
        izquierda: Box<Expresion>,
        derecha: Box<Expresion>,
    },
    Unaria {
        operador: OperadorUnario,
        operando: Box<Expresion>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Parte {
    Literal(String),
    Expresion(Expresion),
}
