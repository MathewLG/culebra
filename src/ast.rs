//! El árbol del programa que produce el análisis sintáctico, tal como lo escribió el usuario.

use crate::error::Posicion;

#[derive(Debug, Clone, PartialEq)]
pub struct Programa {
    pub funciones: Vec<Funcion>,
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

/// Un nombre de tipo tal como aparece en el código, por ejemplo `Entero`.
#[derive(Debug, Clone, PartialEq)]
pub struct TipoEscrito {
    pub nombre: String,
    pub posicion: Posicion,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Sentencia {
    Expresion(Expresion),
    /// `nombre = valor`, o `nombre += valor` cuando `operador` existe.
    Asignacion {
        nombre: String,
        operador: Option<OperadorBinario>,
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
    Para {
        variable: String,
        iterable: Expresion,
        cuerpo: Vec<Sentencia>,
        posicion: Posicion,
    },
    Regresa {
        valor: Option<Expresion>,
        posicion: Posicion,
    },
    Romper(Posicion),
    Continuar(Posicion),
}

impl Sentencia {
    pub fn posicion(&self) -> Posicion {
        match self {
            Sentencia::Expresion(expresion) => expresion.posicion(),
            Sentencia::Asignacion { posicion, .. }
            | Sentencia::Si { posicion, .. }
            | Sentencia::Mientras { posicion, .. }
            | Sentencia::Para { posicion, .. }
            | Sentencia::Regresa { posicion, .. }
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
        argumentos: Vec<Expresion>,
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
            | Expresion::Binaria { posicion, .. }
            | Expresion::Unaria { posicion, .. } => *posicion,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ParteTexto {
    Literal(String),
    Expresion(Expresion),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperadorBinario {
    Suma,
    Resta,
    Multiplicacion,
    Division,
    DivisionEntera,
    Residuo,
    Igual,
    Distinto,
    Menor,
    MenorIgual,
    Mayor,
    MayorIgual,
    Y,
    O,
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
            OperadorBinario::Igual => "==",
            OperadorBinario::Distinto => "!=",
            OperadorBinario::Menor => "<",
            OperadorBinario::MenorIgual => "<=",
            OperadorBinario::Mayor => ">",
            OperadorBinario::MayorIgual => ">=",
            OperadorBinario::Y => "y",
            OperadorBinario::O => "o",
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
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperadorUnario {
    Negativo,
    No,
}
