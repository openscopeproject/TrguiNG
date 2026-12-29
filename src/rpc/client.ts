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

import { Buffer } from "buffer";

import type { PriorityNumberType, SessionAllFieldsType, SessionStatistics, TorrentFieldsType } from "./transmission";
import { SessionAllFields, SessionFields, TorrentAllFields } from "./transmission";
import type { ServerConnection } from "../config";
import type { BandwidthGroup, TorrentBase } from "./torrent";
import React, { useContext } from "react";
import type { Batcher } from "@yornaath/batshit";
import { create, keyResolver } from "@yornaath/batshit";
import { mergeTrackerLists } from "trutil";
import { translate } from "../i18n/translate";

const RUST_BACKEND = "http://127.0.0.1:44321";

class ApiError extends Error { }

interface ApiResponse {
    result: string,
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    arguments?: any,
    tag?: number,
}

export type SessionInfo = Partial<Record<SessionAllFieldsType, unknown>>;

function isApiResponse(response: object): response is ApiResponse {
    return "result" in response && typeof response.result === "string";
}

export type TorrentActionMethodsType =
    | "torrent-start"
    | "torrent-start-now"
    | "torrent-stop"
    | "torrent-verify"
    | "torrent-reannounce"
    | "queue-move-top"
    | "queue-move-bottom"
    | "queue-move-up"
    | "queue-move-down";

export interface TorrentAddParams {
    url?: string,
    metainfo?: string,
    downloadDir: string,
    labels: string[],
    paused: boolean,
    sequential_download: boolean,
    bandwidthPriority: PriorityNumberType,
    unwanted?: number[],
}

interface IpLookupResult {
    ip: string,
    isoCode?: string,
    name?: string,
}

export class TransmissionClient {
    url: string;
    hostname: string;
    headers: Record<string, string>;
    timeout: number;
    sessionInfo: SessionInfo;
    insecure: boolean;
    ipsBatcher: Batcher<IpLookupResult, string>;
    onSessionIdReset?: () => void;

    constructor(connection: ServerConnection, toastNotifications: boolean, toastNotificationSound: boolean, timeout = 15) {
        this.url = encodeURIComponent(connection.url);
        this.headers = {
            "Content-Type": "application/json",
        };
        if (toastNotifications) {
            this.headers["X-TrguiNG-toast"] = "true";
        }
        if (toastNotificationSound) {
            this.headers["X-TrguiNG-sound"] = "true";
        }
        if (connection.username !== "" || connection.password !== "") {
            const auth = "Basic " + Buffer.from(connection.username + ":" + connection.password, "utf-8").toString("base64");
            this.headers.Authorization = auth;
        }
        this.timeout = timeout;
        this.insecure = connection.acceptInvalidCerts === true;
        this.sessionInfo = {};
        this.hostname = "unknown";
        try {
            this.hostname = connection.url === ""
                ? window.location.host
                : new URL(connection.url).hostname;
        } catch {
            // TODO handle errors
            // console.log("Invalid URL", connection.url);
        }
        this.ipsBatcher = create<IpLookupResult, string>({
            fetcher: async (ips: string[]) => {
                return await this.lookupIps(ips);
            },
            resolver: keyResolver("ip"),
        });
    }

    getHeader(headers: Record<string, string>, header: string) {
        for (const h in headers) {
            if (header.toLowerCase() === h.toLowerCase()) {
                return headers[h];
            }
        }
        return null;
    }

    async _sendRpc(data: Record<string, unknown>) {
        const insecureParam = this.insecure ? "&insecure=true" : "";
        const url = this.url === ""
            ? "../rpc"
            : `${RUST_BACKEND}/${data.method === "torrent-get" ? "torrentget" : "post"}?url=${this.url}${insecureParam}`;
        const body = JSON.stringify(data);
        let response = await fetch(
            url, { method: "POST", redirect: "manual", headers: this.headers, body });

        if (response.status === 409) {
            const sid = response.headers.get("X-Transmission-Session-Id");
            if (sid == null) {
                throw new ApiError(translate("rpc.missingSessionId"));
            }
            const previousSid = this.headers["X-Transmission-Session-Id"];
            this.headers["X-Transmission-Session-Id"] = sid;
            // A changed session id means the daemon restarted / session expired;
            // cached data for this server is stale. The first id received after
            // startup is not a reset: dropping the queries then would discard the
            // requests in flight and leave the list empty until the next poll.
            if (previousSid !== undefined && previousSid !== sid) {
                this.onSessionIdReset?.();
            }

            response = await fetch(
                url, { method: "POST", redirect: "manual", headers: this.headers, body });
        }

        if (response.ok) {
            const responseJson = await response.json();

            if (responseJson.result !== "success") {
                console.log("Full response with error:", responseJson);
                throw new ApiError(responseJson.result as string);
            }

            return responseJson;
        } else if (response.type === "opaqueredirect") {
            throw new Error(translate("rpc.redirect"));
        } else if (response.type === "error") {
            throw new Error(translate("rpc.networkError"));
        } else {
            console.log(response);
            throw new Error(translate("rpc.httpError", { status: response.status, statusText: response.statusText }));
        }
    }

    /**
     * Fetches torrents. Returns `[torrents, removed]`. When `diff` is true,
     * requests only torrents that changed since the last poll
     * ("recently-active") and the ids of recently-removed torrents; `removed`
     * is then the list of removed ids. When `diff` is false, `removed` is
     * undefined. Diff mode is supported only by RPC protocol version 15+.
     */
    async getTorrents(fields: TorrentFieldsType[], diff = false): Promise<[TorrentBase[], number[] | undefined]> {
        const request = {
            method: "torrent-get",
            arguments: diff ? { fields, ids: "recently-active" } : { fields },
        };

        const response = await this._sendRpc(request);

        if (!isApiResponse(response)) {
            throw new ApiError(translate("rpc.invalidTorrents"));
        }

        return [
            response.arguments.torrents as TorrentBase[],
            diff ? response.arguments.removed as number[] : undefined,
        ];
    }

    async getTorrentDetails(id: number): Promise<TorrentBase> {
        const request = {
            method: "torrent-get",
            arguments: {
                fields: TorrentAllFields,
                ids: [id],
            },
        };

        const response = await this._sendRpc(request);

        if (!isApiResponse(response)) {
            throw new ApiError(translate("rpc.invalidTorrents"));
        }

        const torrent = response.arguments.torrents.find((torrent: TorrentBase) => torrent.id === id);

        if (torrent === undefined) {
            throw new ApiError(translate("rpc.torrentNotFound", { id }));
        }

        return torrent;
    }

    async _getSession(fields: Readonly<string[]>): Promise<SessionInfo> {
        const request = {
            method: "session-get",
            arguments: { fields },
        };

        const response = await this._sendRpc(request);

        if (!isApiResponse(response)) {
            throw new ApiError(translate("rpc.invalidSession"));
        }

        return response.arguments;
    }

    async getSession(): Promise<SessionInfo> {
        const fields = this.sessionInfo["rpc-version"] === undefined ? SessionAllFields : SessionFields;
        const session = await this._getSession(fields);
        this.sessionInfo = { ...this.sessionInfo, ...session };
        return this.sessionInfo;
    }

    async getSessionFull(): Promise<SessionInfo> {
        const session = await this._getSession(SessionAllFields);
        this.sessionInfo = session;
        return this.sessionInfo;
    }

    async setSession(fields: Record<string, unknown>) {
        const request = {
            method: "session-set",
            arguments: fields,
        };

        await this._sendRpc(request);
    }

    async getSessionStats(): Promise<SessionStatistics> {
        const request = {
            method: "session-stats",
        };

        const response = await this._sendRpc(request);

        return response.arguments;
    }

    async setTorrents(torrentIds: number[], fields: Record<string, unknown>) {
        const request = {
            method: "torrent-set",
            arguments: { ...fields, ids: torrentIds },
        };

        await this._sendRpc(request);
    }

    async torrentAction(method: TorrentActionMethodsType, torrentIds: number[]) {
        const request = {
            method,
            arguments: { ids: torrentIds },
        };

        await this._sendRpc(request);
    }

    async torrentRemove(torrentIds: number[], deleteLocalData: boolean) {
        const request = {
            method: "torrent-remove",
            arguments: { ids: torrentIds, "delete-local-data": deleteLocalData },
        };

        await this._sendRpc(request);
    }

    /**
     * Moves torrent(s)
     * @param torrentIds id's of torrents to move
     * @param location the new torrent location
     * @param move if true, move from previous location. otherwise, search "location" for files
     */
    async torrentMove(torrentIds: number[], location: string, move: boolean) {
        const request = {
            method: "torrent-set-location",
            arguments: {
                ids: torrentIds,
                location,
                move,
            },
        };

        await this._sendRpc(request);
    }

    async torrentRenamePath(torrentId: number, path: string, name: string) {
        const request = {
            method: "torrent-rename-path",
            arguments: {
                ids: [torrentId],
                path,
                name,
            },
        };

        await this._sendRpc(request);
    }

    async torrentAdd(params: TorrentAddParams) {
        const { url, unwanted, downloadDir, ...other } = params;
        const request = {
            method: "torrent-add",
            arguments: {
                filename: url,
                "download-dir": downloadDir !== "" ? downloadDir : undefined,
                "files-unwanted": unwanted,
                ...other,
            },
        };

        return await this._sendRpc(request);
    }

    async testPort() {
        const request = {
            method: "port-test",
        };

        return await this._sendRpc(request);
    }

    async updateBlocklist() {
        const request = {
            method: "blocklist-update",
        };

        const response = await this._sendRpc(request);

        return response.arguments["blocklist-size"] as number;
    }

    async getBandwidthGroups(): Promise<BandwidthGroup[]> {
        const request = {
            method: "group-get",
        };

        const response = await this._sendRpc(request);

        return response.arguments.group;
    }

    async setBandwidthGroup(group: BandwidthGroup) {
        const request = {
            method: "group-set",
            arguments: group,
        };

        return await this._sendRpc(request);
    }

    async addTrackers(id: number, trackers: string[]) {
        const getRequest = {
            method: "torrent-get",
            arguments: {
                fields: ["trackerList"],
                ids: [id],
            },
        };

        const response = await this._sendRpc(getRequest);
        if (!isApiResponse(response)) {
            throw new ApiError(translate("rpc.invalidTorrents"));
        }

        const torrents = response.arguments.torrents;

        if (!Array.isArray(torrents) || torrents.length < 1) {
            throw new ApiError(translate("rpc.noTorrent"));
        }

        const currentTrackers = (torrents[0].trackerList as string)
            .split("\n\n")
            .map((tier) => tier.split("\n").filter((s) => s !== ""));

        const newTrackers = trackers.join("\n").split("\n\n").map((tier) => tier.split("\n"));

        const mergedTrackers = mergeTrackerLists(currentTrackers, newTrackers);

        await this.setTorrents([id], {
            trackerList: mergedTrackers.map((tier) => tier.join("\n")).join("\n\n"),
        });
    }

    async lookupIps(ips: string[]) {
        const url = `${RUST_BACKEND}/iplookup`;
        const body = JSON.stringify(ips);

        const response = await fetch(url, { method: "POST", body, headers: { "Content-Type": "application/json" } });

        if (response.ok) {
            return await response.json();
        } else {
            console.log(response);
            throw new Error(`Server returned error: ${response.status} (${response.statusText})`);
        }
    }
}

export const ClientContext = React.createContext(
    new TransmissionClient({ url: "", username: "", password: "" }, false, false));

export function useTransmissionClient() {
    return useContext(ClientContext);
}
