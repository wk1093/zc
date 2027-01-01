const path = require('path');
const vscode = require('vscode');
const { LanguageClient, TransportKind } = require('vscode-languageclient/node');

let client;

function getWorkspaceFolder() {
  const folder = vscode.workspace.workspaceFolders && vscode.workspace.workspaceFolders[0];
  return folder ? folder.uri.fsPath : undefined;
}

function expandValue(value, workspaceFolder) {
  if (typeof value !== 'string') {
    return value;
  }

  const folder = workspaceFolder || '';
  const basename = folder ? path.basename(folder) : '';
  return value
    .replaceAll('${workspaceFolder}', folder)
    .replaceAll('${workspaceFolderBasename}', basename);
}

function getServerOptions() {
  if (!vscode.workspace.isTrusted) {
    return undefined;
  }
  const config = vscode.workspace.getConfiguration('zc');
  const workspaceFolder = getWorkspaceFolder();
  const command = expandValue(config.get('languageServer.command', 'zc'), workspaceFolder).trim();
  if (!command) {
    return undefined;
  }

  const args = config
    .get('languageServer.args', ['lsp'])
    .map((arg) => expandValue(arg, workspaceFolder));
  const cwdSetting = config.get('languageServer.cwd', '${workspaceFolder}');
  const cwd = expandValue(cwdSetting, workspaceFolder) || workspaceFolder;

  return {
    command,
    args,
    transport: TransportKind.stdio,
    options: cwd ? { cwd } : undefined,
  };
}

async function startClient() {
  if (client) {
    return client;
  }

  const serverOptions = getServerOptions();
  if (!serverOptions) {
    return undefined;
  }

  const clientOptions = {
    documentSelector: [{ scheme: 'file', language: 'zc' }],
  };

  const next = new LanguageClient('zcLanguageServer', 'ZC Language Server', serverOptions, clientOptions);
  client = next;
  try {
    await next.start();
  } catch (error) {
    if (client === next) {
      client = undefined;
    }
    throw error;
  }
  return next;
}

async function restartClient() {
  if (client) {
    const oldClient = client;
    client = undefined;
    await oldClient.stop();
  }
  return startClient();
}

async function activate(context) {
  context.subscriptions.push(
    vscode.commands.registerCommand('zc.restartLanguageServer', async () => {
      try {
        if (await restartClient()) {
          vscode.window.showInformationMessage('ZC language server restarted.');
        } else {
          vscode.window.showWarningMessage('The ZC language server requires a trusted workspace and a non-empty zc.languageServer.command.');
        }
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        vscode.window.showErrorMessage(`Failed to restart ZC language server: ${message}`);
      }
    })
  );

  context.subscriptions.push(
    vscode.workspace.onDidChangeConfiguration(async (event) => {
      if (event.affectsConfiguration('zc.languageServer')) {
        try {
          await restartClient();
        } catch (error) {
          const message = error instanceof Error ? error.message : String(error);
          vscode.window.showErrorMessage(`Failed to restart ZC language server: ${message}`);
        }
      }
    })
  );

  context.subscriptions.push(vscode.workspace.onDidGrantWorkspaceTrust(async () => {
    try {
      await startClient();
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      vscode.window.showErrorMessage(`Failed to start ZC language server: ${message}`);
    }
  }));

  try {
    await startClient();
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    vscode.window.showErrorMessage(`Failed to start ZC language server: ${message}`);
  }
}

async function deactivate() {
  if (!client) {
    return undefined;
  }
  const oldClient = client;
  client = undefined;
  return oldClient.stop();
}

module.exports = {
  activate,
  deactivate,
};