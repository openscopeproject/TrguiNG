/**
 * TrguiNG - next gen remote GUI for transmission torrent daemon
 * Copyright (C) 2023  qu1ck (mail at qu1ck.org)
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU Affero General Public License as published
 * by the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU Affero General Public License for more details.
 *
 * You should have received a copy of the GNU Affero General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */

import type { EventCallback } from "@tauri-apps/api/event";
import type { CloseRequestedEvent, PhysicalPosition, PhysicalSize } from "@tauri-apps/api/window";
import type { DragDropEvent } from "@tauri-apps/api/webview";
import { translate } from "./i18n/translate";

export const TAURI = Object.prototype.hasOwnProperty.call(window, "__TAURI__");
const realAppWindow = TAURI ? (await import(/* webpackMode: "lazy-once" */ "@tauri-apps/api/window")).getCurrentWindow() : undefined;
const WebviewWindow = TAURI
    ? (await import(/* webpackMode: "lazy-once" */ "@tauri-apps/api/webviewWindow")).WebviewWindow
    : undefined;
const fs = TAURI
    ? (await import(/* webpackMode: "lazy-once" */ "@tauri-apps/plugin-fs"))
    : undefined;
const clipboard = TAURI
    ? (await import(/* webpackMode: "lazy-once" */ "@tauri-apps/plugin-clipboard-manager"))
    : undefined;

export const appWindow = {
    emit: async (event: string, payload?: unknown) => await realAppWindow?.emit(event, payload),
    listen: async <T>(event: string, handler: EventCallback<T>) =>
        await realAppWindow?.listen(event, handler) ?? (() => { }),
    once: async <T>(event: string, handler: EventCallback<T>) => await realAppWindow?.once(event, handler),
    onDragDropEvent: async (handler: EventCallback<DragDropEvent>) =>
        await realAppWindow?.onDragDropEvent(handler) ?? (() => { }),
    onCloseRequested: async (handler: (event: CloseRequestedEvent) => void | Promise<void>) =>
        await realAppWindow?.onCloseRequested(handler),
    onFocusChanged: async (handler: EventCallback<boolean>) =>
        await realAppWindow?.onFocusChanged(handler),
    onResized: async (handler: EventCallback<PhysicalSize>) =>
        await realAppWindow?.onResized(handler),
    onMoved: async (handler: EventCallback<PhysicalPosition>) =>
        await realAppWindow?.onMoved(handler),

    getSize: async () => {
        const PhysicalSize = (await import(/* webpackMode: "lazy-once" */ "@tauri-apps/api/window")).PhysicalSize;
        return await realAppWindow?.innerSize() || new PhysicalSize(1024, 800);
    },
    setSize: async (size: [number, number]) => {
        if (realAppWindow !== undefined) {
            const PhysicalSize = (await import(/* webpackMode: "lazy-once" */ "@tauri-apps/api/window")).PhysicalSize;
            await realAppWindow.setSize(new PhysicalSize(...size));
        }
    },
    setPosition: async (position: [number, number]) => {
        if (realAppWindow !== undefined) {
            const PhysicalPosition = (await import(/* webpackMode: "lazy-once" */ "@tauri-apps/api/window")).PhysicalPosition;
            await realAppWindow.setPosition(new PhysicalPosition(...position));
        }
    },

    isMinimized: async () => await realAppWindow?.isMinimized() ?? false,
    hide: async () => await realAppWindow?.hide(),
    show: async () => await realAppWindow?.show(),
    center: async () => await realAppWindow?.center(),
    unminimize: async () => await realAppWindow?.unminimize(),
    setFocus: async () => await realAppWindow?.setFocus(),
    setTitle: async (title: string) => await realAppWindow?.setTitle(title),
};

export const invoke = TAURI
    ? (await import(/* webpackMode: "lazy-once" */ "@tauri-apps/api/core")).invoke
    : async <T>() =>
        await Promise.reject<T>(new Error(translate("native.errors.notAvailable")));

export const dialogOpen = TAURI
    ? (await import(/* webpackMode: "lazy-once" */ "@tauri-apps/plugin-dialog")).open
    : async () =>
        await Promise.reject<string[] | string | null>(new Error(translate("native.errors.notAvailable")));

export const dialogSave = TAURI
    ? (await import(/* webpackMode: "lazy-once" */ "@tauri-apps/plugin-dialog")).save
    : async () =>
        await Promise.reject<string | null>(new Error(translate("native.errors.notAvailable")));

export async function makeCreateTorrentView() {
    if (WebviewWindow !== undefined) {
        const webview = new WebviewWindow(`createtorrent-${Math.floor(Math.random() * 2 ** 30)}`, {
            url: "createtorrent.html",
            width: 550,
            height: 730,
            visible: true,
            center: true,
            maximizable: false,
            title: translate("createTorrent.title"),
        });
        await webview.once("tauri://error", (e) => {
            console.log("Webview error", e);
        });
    }
}

const configFile = "trguing.json";

export async function readConfigText() {
    if (fs !== undefined) {
        return await fs.readTextFile(configFile, { baseDir: fs.BaseDirectory.Config });
    } else {
        return localStorage.getItem("trguing-config") ?? "{}";
    }
}

const configFileTmp = `${configFile}.tmp`;

let configWriteQueue: Promise<void> = Promise.resolve();

export function writeConfigText(contents: string): Promise<void> {
    const write = configWriteQueue.then(async () => {
        if (fs !== undefined) {
            // Write to a temporary file and rename it into place so that an
            // interrupted write cannot leave the config file truncated.
            await fs.writeTextFile(configFileTmp, contents, { baseDir: fs.BaseDirectory.Config });
            await fs.rename(configFileTmp, configFile, {
                oldPathBaseDir: fs.BaseDirectory.Config,
                newPathBaseDir: fs.BaseDirectory.Config,
            });
        } else {
            localStorage.setItem("trguing-config", contents);
        }
    });
    configWriteQueue = write.catch(() => { });
    return write;
}

export function copyToClipboard(text: string) {
    if (TAURI) void clipboard?.writeText(text);
    else {
        const textArea = document.createElement("textarea");
        textArea.value = text;

        document.body.appendChild(textArea);
        textArea.focus();
        textArea.select();

        try {
            document.execCommand("copy");
        } catch (err) {
            console.error("Can not copy to clipboard.", err);
        }

        document.body.removeChild(textArea);
    }
}

export async function saveJsonFile(contents: string, filename: string) {
    if (fs !== undefined) {
        dialogSave({
            title: translate("modals.common.saveInterfaceSettings"),
            defaultPath: filename,
            filters: [{
                name: "JSON",
                extensions: ["json"],
            }],
        }).then((path) => {
            if (path != null) {
                void invoke("save_text_file", { contents, path });
            }
        }).catch(console.error);
    } else {
        const blob = new Blob([contents], { type: "application/json" });
        const link = document.createElement("a");
        const objurl = URL.createObjectURL(blob);
        link.download = filename;
        link.href = objurl;
        link.click();
    }
}

export async function loadJsonFile(): Promise<string> {
    if (fs !== undefined) {
        return await new Promise((resolve, reject) => {
            dialogOpen({
                title: translate("modals.common.selectInterfaceSettingsFile"),
                filters: [{
                    name: "JSON",
                    extensions: ["json"],
                }],
            }).then((path) => {
                if (path != null) {
                    invoke<string>("load_text_file", { path }).then(resolve).catch(reject);
                }
            }).catch(reject);
        });
    } else {
        return await new Promise((resolve, reject) => {
            const input = document.createElement("input");
            input.type = "file";
            input.accept = ".json";
            input.onchange = () => {
                const files = input.files;
                if (files == null) reject(new Error(translate("modals.common.fileNotChosen")));
                else {
                    const reader = new FileReader();
                    reader.onload = () => {
                        resolve(reader.result as string);
                    };
                    reader.onerror = () => {
                        reject(new Error(translate("modals.common.unableToReadFile")));
                    };
                    reader.readAsText(files[0], "UTF-8");
                }
            };
            input.click();
        });
    }
}
