// Arranca `culebra lsp` y conecta el editor con él.
const vscode = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

let cliente;

function activate(context) {
  const ruta = vscode.workspace.getConfiguration("culebra").get("ruta") || "culebra";
  cliente = new LanguageClient(
    "culebra",
    "Culebra",
    { command: ruta, args: ["lsp"] },
    { documentSelector: [{ scheme: "file", language: "culebra" }] }
  );
  cliente.start().catch((error) => {
    vscode.window.showErrorMessage(
      `No pude arrancar ${ruta} lsp (${error.message}). Instala Culebra o ajusta culebra.ruta.`
    );
  });
  context.subscriptions.push({ dispose: () => cliente && cliente.stop() });
}

function deactivate() {
  return cliente ? cliente.stop() : undefined;
}

module.exports = { activate, deactivate };
