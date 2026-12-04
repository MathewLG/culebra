// Colorea un programa con la gramática, igual que VS Code, y revisa algunos tokens.
const fs = require("fs");
const path = require("path");
const assert = require("assert");
const textmate = require("vscode-textmate");
const oniguruma = require("vscode-oniguruma");

const programa = [
  "usar es::mate",
  "importar geometria",
  "",
  "# un comentario",
  "función área(lado: Decimal) -> Decimal:",
  "    si lado < 0.5 y no verdadero:",
  "        regresa nada",
  '    imprimir("lado {lado:.2f} y {{llaves}}")',
  "    regresa mate.raíz(lado * 2)",
];

async function main() {
  const wasm = fs.readFileSync(require.resolve("vscode-oniguruma/release/onig.wasm")).buffer;
  await oniguruma.loadWASM(wasm);
  const registro = new textmate.Registry({
    onigLib: Promise.resolve({
      createOnigScanner: (fuentes) => new oniguruma.OnigScanner(fuentes),
      createOnigString: (texto) => new oniguruma.OnigString(texto),
    }),
    loadGrammar: async (alcance) => {
      if (alcance !== "source.culebra") return null;
      const ruta = path.join(__dirname, "syntaxes", "culebra.tmLanguage.json");
      return textmate.parseRawGrammar(fs.readFileSync(ruta, "utf8"), ruta);
    },
  });
  const gramatica = await registro.loadGrammar("source.culebra");
  const tokens = [];
  let pila = textmate.INITIAL;
  for (const linea of programa) {
    const resultado = gramatica.tokenizeLine(linea, pila);
    for (const token of resultado.tokens) {
      tokens.push([linea.slice(token.startIndex, token.endIndex), token.scopes.join(" ")]);
    }
    pila = resultado.ruleStack;
  }
  const alcance = (texto) => {
    const encontrado = tokens.find(([t]) => t.trim() === texto);
    assert.ok(encontrado, `no hay token ${texto}: ${JSON.stringify(tokens)}`);
    return encontrado[1];
  };
  const esperado = {
    usar: "keyword.control.import",
    "es::mate": "entity.name.namespace",
    importar: "keyword.control.import",
    "# un comentario": "comment.line",
    función: "storage.type.function",
    área: "entity.name.function",
    Decimal: "support.type",
    si: "keyword.control",
    y: "keyword.operator.logical",
    verdadero: "constant.language",
    nada: "constant.language",
    "0.5": "constant.numeric",
    "{{": "constant.character.escape",
    ":.2f": "storage.modifier.format",
    raíz: "entity.name.function.call",
  };
  for (const [texto, esperada] of Object.entries(esperado)) {
    assert.ok(alcance(texto).includes(esperada), `${texto}: ${alcance(texto)}`);
  }
  // Dentro de la interpolación, lado es código y no texto suelto.
  const dentro = tokens.filter(([t, a]) => t === "lado" && a.includes("meta.interpolation"));
  assert.strictEqual(dentro.length, 1);
  console.log(`la gramática colorea bien ${Object.keys(esperado).length + 1} casos`);
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
