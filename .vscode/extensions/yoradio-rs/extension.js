"use strict";

const { execFile } = require("node:child_process");
const fs = require("node:fs/promises");
const path = require("node:path");
const vscode = require("vscode");

const PROJECT = "yoRadio-rs";
const PORT_KEY = "port";
const WINDOWS = process.platform === "win32";

/** The commands in the order of the panel. `script` is the name in `scripts`. */
function projectCommands() {
    const { t } = vscode.l10n;
    return [
        {
            id: "setup",
            group: "board",
            icon: "cloud-download",
            name: t("Setup"),
            tooltip: t("Install ESP-IDF, once (several GB)"),
            script: "setup",
        },
        {
            id: "wifi",
            group: "board",
            icon: "radio-tower",
            name: t("Wi-Fi"),
            tooltip: t("Edit the Wi-Fi networks and send them to the board"),
            script: "wifi",
            usesPort: true,
        },
        {
            id: "build",
            group: "board",
            icon: "check",
            name: t("Build"),
            tooltip: t("Build the firmware"),
            script: "build",
        },
        {
            id: "flash",
            group: "board",
            icon: "arrow-right",
            name: t("Flash"),
            tooltip: t("Build, flash the board and show its log"),
            script: "flash",
            usesPort: true,
        },
        {
            id: "monitor",
            group: "board",
            icon: "output",
            name: t("Monitor"),
            tooltip: t("Restart the board and show its log"),
            script: "monitor",
            usesPort: true,
        },
        {
            id: "simulator",
            group: "computer",
            icon: "play",
            name: t("Simulator"),
            tooltip: t("Show the radio in a window, without a board"),
            cargo: ["run"],
        },
        {
            id: "check",
            group: "computer",
            icon: "checklist",
            name: t("All checks"),
            tooltip: t("Check the code and build everything"),
            script: "check",
        },
    ];
}

/** The open folder that holds the project, if several are open. */
async function projectFolder() {
    for (const folder of vscode.workspace.workspaceFolders ?? []) {
        const found = await vscode.workspace.findFiles(
            new vscode.RelativePattern(folder, "scripts/flash.sh"),
            null,
            1,
        );
        if (found.length > 0) {
            return folder;
        }
    }
    return undefined;
}

/**
 * Started without a shell: a login shell changes the order of PATH, and ESP-IDF would then pick another
 * Python than the one it was installed with.
 */
function execution(command, folder, port) {
    const options = { cwd: folder.uri.fsPath };
    if (command.script === undefined) {
        return new vscode.ProcessExecution("cargo", command.cargo, options);
    }
    const args = command.usesPort && port !== undefined ? [port] : [];
    const script = path.join(folder.uri.fsPath, "scripts", command.script);
    if (WINDOWS) {
        // Windows does not run scripts from the internet unless told to.
        const start = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", `${script}.ps1`];
        return new vscode.ProcessExecution("powershell.exe", [...start, ...args], options);
    }
    return new vscode.ProcessExecution(`${script}.sh`, args, options);
}

/** The log keeps the port busy, so it is closed before another command needs the port. */
async function closeMonitor() {
    const monitor = vscode.tasks.taskExecutions.find(
        ({ task }) => task.source === PROJECT && task.name === vscode.l10n.t("Monitor"),
    );
    if (monitor === undefined) {
        return;
    }
    const ended = new Promise((resolve) => {
        const listener = vscode.tasks.onDidEndTask((event) => {
            if (event.execution === monitor) {
                listener.dispose();
                resolve();
            }
        });
    });
    monitor.terminate();
    await ended;
}

/** The names in the registry, for example COM3. */
function windowsPorts() {
    return new Promise((resolve) => {
        // Fails when the computer has never had a serial port.
        execFile("reg", ["query", "HKLM\\HARDWARE\\DEVICEMAP\\SERIALCOMM"], (error, output) => {
            const names = error ? [] : (output.match(/\bCOM\d+(?=\s*$)/gm) ?? []);
            resolve(names.sort((a, b) => Number(a.slice(3)) - Number(b.slice(3))));
        });
    });
}

/** Without the ports that are never a board. */
async function unixPorts() {
    const names = await fs.readdir("/dev");
    return names
        .filter((name) => /^(cu\.|ttyUSB|ttyACM)/.test(name))
        .filter((name) => !/^cu\.(Bluetooth|debug-console|wlan-debug)/.test(name))
        .sort()
        .map((name) => `/dev/${name}`);
}

/** Returns whether a port was chosen. */
async function choosePort(state) {
    const { t } = vscode.l10n;
    const automatic = { label: t("Automatic"), description: t("Search for the board"), port: undefined };
    const ports = (await (WINDOWS ? windowsPorts() : unixPorts())).map((port) => ({ label: port, port }));
    const chosen = await vscode.window.showQuickPick([automatic, ...ports], {
        placeHolder: t("Port of the board"),
    });
    if (chosen === undefined) {
        return false;
    }
    await state.update(PORT_KEY, chosen.port);
    return true;
}

async function run(command, folder, state) {
    if (command.usesPort) {
        await closeMonitor();
    }
    const task = new vscode.Task(
        { type: "process" },
        folder,
        command.name,
        PROJECT,
        execution(command, folder, state.get(PORT_KEY)),
        [],
    );
    // The scripts ask questions and the log is closed with a key: the terminal takes the keyboard.
    task.presentationOptions = { focus: true, panel: vscode.TaskPanelKind.Dedicated };
    await vscode.tasks.executeTask(task);
}

/** The panel behind the icon at the side: the commands in two groups. */
class CommandTree {
    constructor(commands, state) {
        this.commands = commands;
        this.state = state;
        this.changed = new vscode.EventEmitter();
        this.onDidChangeTreeData = this.changed.event;
    }

    refresh() {
        this.changed.fire();
    }

    port() {
        return {
            id: "port",
            icon: "plug",
            name: vscode.l10n.t("Port"),
            tooltip: this.state.get(PORT_KEY) ?? vscode.l10n.t("Automatic"),
        };
    }

    getChildren(element) {
        if (element === undefined) {
            return [
                { group: "board", name: vscode.l10n.t("Board") },
                { group: "computer", name: vscode.l10n.t("Computer") },
            ];
        }
        const commands = this.commands.filter((command) => command.group === element.group);
        return element.group === "board" ? [this.port(), ...commands] : commands;
    }

    getTreeItem(element) {
        if (element.id === undefined) {
            return new vscode.TreeItem(element.name, vscode.TreeItemCollapsibleState.Expanded);
        }
        const item = new vscode.TreeItem(element.name);
        item.description = element.tooltip;
        item.tooltip = element.tooltip;
        item.iconPath = new vscode.ThemeIcon(element.icon);
        item.command = { command: `yoradio-rs.${element.id}`, title: element.name };
        return item;
    }
}

async function activate(context) {
    const folder = await projectFolder();
    if (folder === undefined) {
        return;
    }
    const state = context.workspaceState;
    const commands = projectCommands();
    const tree = new CommandTree(commands, state);
    const view = vscode.window.createTreeView("yoradio-rs.commands", { treeDataProvider: tree });
    // The translated name in package.json is not used for an extension installed from the project.
    view.title = vscode.l10n.t("Commands");
    for (const command of commands) {
        context.subscriptions.push(
            vscode.commands.registerCommand(`yoradio-rs.${command.id}`, () => run(command, folder, state)),
        );
    }
    context.subscriptions.push(
        vscode.commands.registerCommand("yoradio-rs.port", async () => {
            if (await choosePort(state)) {
                tree.refresh();
            }
        }),
        view,
    );
}

module.exports = { activate };
