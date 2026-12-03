//! El árbol del programa que produce el análisis sintáctico.

use crate::error::Posicion;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Programa {
    pub funciones: Vec<Funcion>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Funcion {
    pub nombre: String,
    pub cuerpo: Vec<Sentencia>,
    pub posicion: Posicion,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sentencia {
    Expresion(Expresion),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expresion {
    Texto {
        valor: String,
        posicion: Posicion,
    },
    Llamada {
        nombre: String,
        argumentos: Vec<Expresion>,
        posicion: Posicion,
    },
}

impl Expresion {
    pub fn posicion(&self) -> Posicion {
        match self {
            Expresion::Texto { posicion, .. } | Expresion::Llamada { posicion, .. } => *posicion,
        }
    }
}
