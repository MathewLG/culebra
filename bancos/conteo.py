# El mismo conteo de palabras que conteo.clb.
from dataclasses import dataclass


@dataclass
class Conteo:
    palabra: str
    veces: int


def contar(ruta):
    conteos = {}
    with open(ruta, encoding="utf-8") as archivo:
        for linea in archivo:
            for palabra in linea.lower().split():
                conteos[palabra] = conteos.get(palabra, 0) + 1
    resultado = [Conteo(palabra, veces) for palabra, veces in conteos.items()]
    resultado.sort(key=lambda c: c.veces, reverse=True)
    return resultado


def principal():
    conteos = contar("target/bancos/texto.txt")
    print(len(conteos))
    for c in conteos[:10]:
        print(f"{c.palabra}: {c.veces}")


principal()
