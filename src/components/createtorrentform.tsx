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

import { Box, Button, Checkbox, Flex, Group, Slider, Text, TextInput, Textarea, useMantineColorScheme } from "@mantine/core";
import { useForm } from "@mantine/form";
import React, { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { appVersion } from "./modals/version";
import { ProgressBar } from "./progressbar";
import { bytesToHumanReadableStr, fileSystemSafeName } from "trutil";
import classes from "./createtorrentform.module.css";
const { appWindow, invoke, dialogOpen, dialogSave } = await import(/* webpackChunkName: "taurishim" */"taurishim");

interface FormValues {
    path: string,
    name: string,
    pieceLength: number,
    announceList: string[],
    comment: string,
    source: string,
    private: boolean,
    urlList: string[],
    version: string,
}

const textAreaClassNames = {
    root: classes.textAreaRoot,
    wrapper: classes.textAreaWrapper,
    input: classes.textAreaInput,
};

const byteLabel = (b: number) => {
    if (b >= 1024 * 1024) return `${b / 1024 / 1024} MB`;
    if (b >= 1024) return `${b / 1024} KB`;
    return `${b} B`;
};

function defaultTorrentSavePath(sourcePath: string, name: string) {
    let fileName = fileSystemSafeName(name);
    if (!fileName.toLowerCase().endsWith(".torrent")) fileName += ".torrent";
    const separatorIndex = Math.max(sourcePath.lastIndexOf("/"), sourcePath.lastIndexOf("\\"));
    if (separatorIndex < 0) return fileName;
    return sourcePath.substring(0, separatorIndex + 1) + fileName;
}

export interface CreateTorrentFormProps {
    colorScheme: "dark" | "light",
    defaultTrackers: string[],
}

interface CreateCheckResult {
    notFound?: boolean,
    error?: string,
    complete?: string,
    inProgress?: {
        hashed: number,
        total: number,
    },
}

interface GetFileStatsResult {
    files: number,
    size: number,
}

interface InfobarState {
    state: "idle" | "calculating" | "sizes" | "error" | "generating" | "done",
    sizes?: GetFileStatsResult,
    error: string,
    hash: string,
}

export default function CreateTorrentForm({ colorScheme, defaultTrackers }: CreateTorrentFormProps) {
    const { t } = useTranslation();
    const { setColorScheme } = useMantineColorScheme();
    const [pieces, setPieces] = useState({
        done: 0,
        total: 0,
    });
    const [state, setState] = useState<InfobarState>({
        state: "idle",
        error: "",
        hash: "",
    });

    useEffect(() => {
        const title = t("createTorrent.title");
        document.title = title;
        void appWindow.setTitle(title);
    }, [t]);

    const form = useForm<FormValues>({
        initialValues: {
            path: "",
            name: "",
            pieceLength: 2 ** 18,
            comment: "",
            source: "",
            private: false,
            announceList: [],
            urlList: [],
            version: appVersion.gitVersion,
        },
    });

    useEffect(() => {
        setColorScheme(colorScheme);
    }, [colorScheme, setColorScheme]);

    const { setFieldValue } = form;

    const setPathAndCalculate = useCallback((path: string[] | string | null) => {
        if (typeof path !== "string") return;
        setFieldValue("path", path);
        const name = path.split(/[\\/]/).pop() ?? "";
        setFieldValue("name", name);
        setState({
            state: "calculating",
            error: "",
            hash: "",
        });
        invoke<GetFileStatsResult>("get_file_stats", { path }).then((sizes) => {
            if (sizes.files === -1) {
                setState({
                    state: "error",
                    error: t("createTorrent.errors.calculateSizes"),
                    hash: "",
                });
                return;
            }
            setState({
                state: "sizes",
                sizes,
                error: "",
                hash: "",
            });
            // suggest appropriate piece size
            let pieceLength = Math.ceil(Math.log2(sizes.size / 2000));
            if (pieceLength < 18) pieceLength = 18; // at least 256KB
            if (pieceLength > 24) pieceLength = 24; // at most 16MB
            setFieldValue("pieceLength", 2 ** pieceLength);
        }).catch((error) => {
            setState({ state: "error", error, hash: "" });
            clearInterval(timer.current);
        });
    }, [setFieldValue, t]);

    const onBrowseFile = useCallback(() => {
        dialogOpen({
            title: t("createTorrent.dialog.selectFile"),
            defaultPath: form.values.path === "" ? undefined : form.values.path,
            multiple: false,
        }).then(setPathAndCalculate).catch(console.error);
    }, [form.values.path, setPathAndCalculate, t]);

    const onBrowseDirectory = useCallback(() => {
        dialogOpen({
            title: t("createTorrent.dialog.selectDirectory"),
            defaultPath: form.values.path === "" ? undefined : form.values.path,
            directory: true,
        }).then(setPathAndCalculate).catch(console.error);
    }, [form.values.path, setPathAndCalculate, t]);

    const timer = useRef(0);

    const onGenerate = useCallback(() => {
        invoke("create_torrent", { info: form.values }).then(() => {
            clearInterval(timer.current);

            timer.current = window.setInterval(() => {
                invoke<CreateCheckResult>("check_create_torrent").then((result) => {
                    setState({ state: "generating", error: "", hash: "" });
                    if (result.error !== undefined) {
                        setState({ state: "error", error: result.error, hash: "" });
                        clearInterval(timer.current);
                    }
                    if (result.complete !== undefined) {
                        setState({ state: "done", error: "", hash: result.complete });
                        clearInterval(timer.current);
                    }
                    if (result.notFound !== undefined) {
                        setState({ state: "error", error: t("createTorrent.errors.notFound"), hash: "" });
                        clearInterval(timer.current);
                    }
                    if (result.inProgress !== undefined) {
                        setPieces({ done: result.inProgress.hashed, total: result.inProgress.total });
                    }
                }).catch((error) => {
                    setState({ state: "error", error, hash: "" });
                    clearInterval(timer.current);
                });
            }, 500);
        }).catch((error) => {
            setState({ state: "error", error, hash: "" });
        });
    }, [form.values, t]);

    const onCancel = useCallback(() => {
        clearInterval(timer.current);
        invoke("cancel_create_torrent").then(() => {
            setState({ state: "idle", error: "", hash: "" });
        }).catch((error) => {
            setState({ state: "error", error, hash: "" });
        });
    }, []);

    const onSave = useCallback(() => {
        dialogSave({
            title: t("createTorrent.dialog.saveTorrentFile"),
            defaultPath: defaultTorrentSavePath(form.values.path, form.values.name),
            filters: [{
                name: t("modals.common.torrentFile"),
                extensions: ["torrent"],
            }],
        }).then((path) => {
            if (path != null) {
                const isSourcePath = navigator.platform.startsWith("Win") || navigator.platform.startsWith("Mac")
                    ? path.toLowerCase() === form.values.path.toLowerCase()
                    : path === form.values.path;
                const savePath = isSourcePath ? `${path}.torrent` : path;
                invoke("save_create_torrent", { path: savePath }).then(() => {
                    setState({ state: "idle", error: "", hash: "" });
                }).catch((error) => {
                    setState({ state: "error", error, hash: "" });
                });
            }
        }).catch(console.error);
    }, [form.values.name, form.values.path, t]);

    const addDefaultTrackers = useCallback(() => {
        let list = form.values.announceList;
        list = [...list, ...defaultTrackers];
        form.setFieldValue("announceList", list);
    }, [defaultTrackers, form]);

    const browseDisabled = ["calculating", "generating"].includes(state.state);

    return (
        <Flex
            direction="column"
            h="100%"
            w="100%"
            p="lg"
            gap="md"
        >
            <Group align="flex-end">
                <TextInput
                    label={t("createTorrent.selectFileOrDirectory")}
                    {...form.getInputProps("path")}
                    style={{ flexGrow: 1 }}
                    readOnly
                    autoComplete="off"
                    autoCorrect="off"
                    autoCapitalize="off"
                    spellCheck="false"
                />
                <Button onClick={onBrowseFile} disabled={browseDisabled}>{t("createTorrent.file")}</Button>
                <Button onClick={onBrowseDirectory} disabled={browseDisabled}>{t("createTorrent.directory")}</Button>
            </Group>
            <TextInput
                label={t("createTorrent.torrentName")}
                {...form.getInputProps("name")}
                autoComplete="off"
                autoCorrect="off"
                autoCapitalize="off"
                spellCheck="false"
            />
            <Text fz="sm">{t("createTorrent.pieceSize")}</Text>
            <Slider
                pt="2.5rem"
                mt="-0.5rem"
                pb="0.5rem"
                px="1rem"
                scale={(v) => 2 ** v}
                step={1}
                min={14}
                max={28}
                labelAlwaysOn
                label={byteLabel}
                value={Math.log2(form.values.pieceLength)}
                onChange={(value) => { form.setFieldValue("pieceLength", 2 ** value); }}
            />
            <TextInput
                label={t("createTorrent.comment")}
                {...form.getInputProps("comment")}
            />
            <TextInput
                label={t("createTorrent.source")}
                {...form.getInputProps("source")}
                autoComplete="off"
                autoCorrect="off"
                autoCapitalize="off"
                spellCheck="false"
            />
            <Checkbox
                label={t("createTorrent.privateTorrent")}
                {...form.getInputProps("private", { type: "checkbox" })}
            />
            <Group align="flex-end">
                <Box style={{ flexGrow: 1 }}>{t("createTorrent.trackerList")}</Box>
                <Button onClick={addDefaultTrackers}>{t("createTorrent.addDefaultList")}</Button>
            </Group>
            <Textarea
                classNames={textAreaClassNames}
                value={form.values.announceList.join("\n")}
                onChange={(e) => { form.setFieldValue("announceList", e.target.value.split("\n")); }}
            />
            <Textarea
                classNames={textAreaClassNames}
                label={t("createTorrent.webSeeds")}
                value={form.values.urlList.join("\n")}
                onChange={(e) => { form.setFieldValue("urlList", e.target.value.split("\n")); }}
            />
            <Box h="1.5rem">
                {state.state === "error"
                    && <Text c="red">{state.error}</Text>}
                {state.state === "calculating"
                    && <Text>{t("createTorrent.calculating")}</Text>}
                {state.state === "sizes"
                    && <Text>
                        {t("createTorrent.fileSummary", {
                            count: state.sizes?.files ?? 1,
                            size: bytesToHumanReadableStr(state.sizes?.size ?? 0),
                            pieces: t("createTorrent.pieceCount", { count: Math.ceil((state.sizes?.size ?? 0) / form.values.pieceLength) }),
                        })}
                    </Text>}
                {state.state === "generating"
                    && <ProgressBar
                        now={pieces.done}
                        max={Math.max(pieces.total, 1)}
                        label={t("createTorrent.hashing", { done: pieces.done, total: pieces.total })}
                        animate
                    />}
                {state.state === "done"
                    && <Text>{t("createTorrent.infohash", { hash: state.hash })}</Text>}
            </Box>
            <Group justify="center">
                {(["idle", "error", "calculating", "sizes"].includes(state.state))
                    && <Button miw="10rem" onClick={onGenerate} disabled={state.state === "calculating"}>{t("createTorrent.generate")}</Button>}
                {state.state === "generating"
                    && <Button miw="10rem" onClick={onCancel} color="red">{t("createTorrent.cancel")}</Button>}
                {state.state === "done"
                    && <Button miw="10rem" onClick={onSave} color="green">{t("createTorrent.save")}</Button>}
            </Group>
        </Flex>
    );
}
