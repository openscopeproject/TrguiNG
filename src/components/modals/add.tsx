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

import { ActionIcon, Box, Button, Checkbox, Divider, Flex, Group, Menu, SegmentedControl, Text, Textarea, TextInput } from "@mantine/core";
import React, { useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import type { ModalState, LocationData } from "./common";
import { HkModal, TorrentLabels, TorrentLocation, useTorrentLocation } from "./common";
import type { PriorityNumberType } from "rpc/transmission";
import { PriorityColors, PriorityStrings } from "rpc/transmission";
import type { Torrent } from "rpc/torrent";
import { useServerTorrentData, useServerRpcVersion } from "rpc/torrent";
import { CachedFileTree } from "cachedfiletree";
import { FileTreeTable, useUnwantedFiles } from "components/tables/filetreetable";
import { notifications } from "@mantine/notifications";
import type { TorrentAddQueryParams } from "queries";
import { useAddTorrent, useFileTree, useMutateTorrentPath, useTorrentAddTrackers } from "queries";
import { AddTorrentPriorityOptions, ConfigContext, ServerConfigContext } from "config";
import type { ServerTabsRef } from "components/servertabs";
import { bytesToHumanReadableStr, decodeMagnetLink, fileSystemSafeName } from "trutil";
import { useToggle, useViewportSize } from "@mantine/hooks";
import * as Icon from "react-bootstrap-icons";
import { useTranslation } from "react-i18next";
import classes from "./add.module.css";
import { useTransmissionClient } from "rpc/client";

const { TAURI, dialogOpen, invoke } = await import(/* webpackChunkName: "taurishim" */"taurishim");

function magnetTextareaRows(viewportHeight: number): { min: number, max: number } {
    if (viewportHeight <= 0) return { min: 6, max: 25 };
    const max = Math.max(3, Math.min(25, Math.floor(viewportHeight * 35 / 2400)));
    return { min: Math.min(6, max), max };
}

interface AddCommonProps extends React.PropsWithChildren {
    opened: boolean,
    location: LocationData,
    labels: string[],
    setLabels: React.Dispatch<string[]>,
    start: boolean,
    setStart: (b: boolean) => void,
    sequential: boolean,
    setSequential: (b: boolean) => void,
    priority: PriorityNumberType,
    setPriority: (p: PriorityNumberType) => void,
    disabled?: boolean,
}

function AddCommon(props: AddCommonProps) {
    const { t } = useTranslation();
    const rpcVersion = useServerRpcVersion();

    return <>
        <TorrentLocation {...props.location} inputLabel={t("modals.add.downloadDirectory")} disabled={props.disabled} />
        {rpcVersion >= 17
            && <TorrentLabels
                labels={props.labels}
                setLabels={props.setLabels}
                inputLabel={t("modals.add.labels")}
                disabled={props.disabled}
            />}
        <Group>
            <Checkbox
                label={t("modals.add.startTorrent")}
                checked={props.start}
                disabled={props.disabled}
                onChange={(e) => { props.setStart(e.currentTarget.checked); }}
                my="xl"
            />
            {rpcVersion >= 18
                && <Checkbox
                    label={t("modals.add.sequential")}
                    checked={props.sequential}
                    disabled={props.disabled}
                    onChange={(e) => { props.setSequential(e.currentTarget.checked); }}
                    my="xl"
                />}
            <div style={{ flexGrow: 1 }} />
            {props.children}
            <SegmentedControl
                color={PriorityColors.get(props.priority)}
                value={String(props.priority)}
                onChange={(value) => { props.setPriority(+value as PriorityNumberType); }}
                disabled={props.disabled}
                data={Array.from(PriorityStrings.entries()).map(([k, v]) => ({
                    value: String(k),
                    label: t(`torrents.priority.${v}`),
                }))}
            />
        </Group>
    </>;
}

interface AddCommonModalProps extends ModalState {
    serverName: string,
    uri: string | File | undefined,
    tabsRef: React.RefObject<ServerTabsRef>,
}

function useCommonProps(opened: boolean) {
    const config = useContext(ConfigContext);
    const location = useTorrentLocation();
    const [labels, setLabels] = useState<string[]>([]);
    const [start, setStart] = useState<boolean>(true);
    const [sequential, setSequential] = useState<boolean>(false);
    const [priority, setPriority] = useState<PriorityNumberType>(0);

    useEffect(() => {
        if (opened) {
            if (config.values.interface.addTorrentStart === "remember selection") {
                setStart(config.values.interface.addTorrentStartSelection);
            } else {
                setStart(config.values.interface.addTorrentStart === "default on");
            }
            if (config.values.interface.addTorrentPriority === "remember selection") {
                setPriority(config.values.interface.addTorrentPrioritySelection);
            } else {
                setPriority((AddTorrentPriorityOptions.indexOf(
                    config.values.interface.addTorrentPriority) - 1) as PriorityNumberType);
            }
            setSequential(config.values.interface.addTorrentSequential);
        }
    }, [config, opened]);

    const props = useMemo<AddCommonProps>(() => ({
        opened,
        location,
        labels,
        setLabels,
        start,
        setStart,
        sequential,
        setSequential,
        priority,
        setPriority,
    }), [opened, location, labels, start, sequential, priority]);

    return useMemo(() => ({
        props,
        onAdd: () => {
            config.values.interface.addTorrentStartSelection = start;
            config.values.interface.addTorrentPrioritySelection = priority;
            config.values.interface.addTorrentSequential = sequential;
        },
    }), [config, props, start, priority, sequential]);
}

function TabSwitchDropdown({ tabsRef }: { tabsRef: React.RefObject<ServerTabsRef> }) {
    const { t } = useTranslation();
    const serverConfig = useContext(ServerConfigContext);

    const [value, setValue] = useState(serverConfig.name);

    useEffect(() => {
        setValue(serverConfig.name);
    }, [serverConfig]);

    const onChange = useCallback((value: string) => {
        setValue(value);
        const tabIndex = tabsRef.current?.getOpenTabs().findIndex((v) => v === value);
        if (tabIndex !== undefined) tabsRef.current?.switchTab(tabIndex);
    }, [tabsRef]);

    return (
        tabsRef.current == null
            ? <></>
            : <Menu shadow="md" width={200} position="bottom-start">
                <Menu.Target>
                    <Button variant="subtle" title={t("modals.add.switchServer")}>
                        {value}
                    </Button>
                </Menu.Target>

                <Menu.Dropdown>
                    {tabsRef.current.getOpenTabs().map((tab) =>
                        <Menu.Item key={tab} onClick={() => { onChange(tab); }}>{tab}</Menu.Item>)}
                </Menu.Dropdown>
            </Menu>
    );
}

interface LinkData {
    link: string,
    magnetData: {
        hash: string,
        trackers: string[],
    } | null,
    existingTorrent: Torrent | undefined,
}

export function AddMagnet(props: AddCommonModalProps) {
    const { t } = useTranslation();
    const { height: viewportHeight } = useViewportSize();
    const magnetRows = magnetTextareaRows(viewportHeight);
    const serverData = useServerTorrentData();
    const [magnet, setMagnet] = useState<string>("");

    useEffect(() => {
        if (props.opened) {
            if (typeof props.uri === "string") setMagnet(props.uri);
            else setMagnet("");
        }
    }, [props.uri, props.opened]);

    const [magnetData, setMagnetData] = useState<{ hash: string, trackers: string[] }>();

    useEffect(() => {
        const links = magnet.split(/\r?\n/).map((l) => l.trim()).filter((l) => l !== "");
        if (links.length > 1) {
            setMagnetData(undefined);
        } else {
            setMagnetData(decodeMagnetLink(magnet));
        }
    }, [magnet]);

    const [existingTorrent, setExistingTorrent] = useState<Torrent>();

    useEffect(() => {
        if (magnetData !== undefined && magnetData.hash !== "") {
            const torrent = serverData.torrents.find((t) => t.hashString === magnetData.hash);
            setExistingTorrent(torrent);
        } else {
            setExistingTorrent(undefined);
        }
    }, [serverData, props.serverName, magnetData]);

    const common = useCommonProps(props.opened);
    const { close } = props;
    const addMutation = useAddTorrent(
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        useCallback((response: any) => {
            const duplicate = response.arguments["torrent-duplicate"];
            if (duplicate !== undefined) {
                notifications.show({
                    title: t("modals.add.notifications.torrentAlreadyExists"),
                    message: duplicate.name,
                    color: "green",
                });
            }
            const added = response.arguments["torrent-added"];
            if (added !== undefined) {
                notifications.show({
                    title: t("modals.add.notifications.torrentAdded"),
                    message: added.name,
                    color: "green",
                });
            }
        }, [t]),
        useCallback((e) => {
            console.error("Failed to add torrent:", e);
            notifications.show({
                title: t("modals.add.notifications.errorAddingTorrent"),
                message: String(e),
                color: "red",
            });
        }, [t]),
    );
    const mutateAddTrackers = useTorrentAddTrackers();

    // capturing client here instead of the mutation hook to maintain it
    // throughout the batch regardless of server switches or closed tabs
    const client = useTransmissionClient();

    const onAdd = useCallback(() => {
        if (magnet === "") return;

        common.onAdd();
        const links = magnet.split(/\r?\n/).map((l) => l.trim()).filter((l) => l !== "");
        if (links.length === 0) return;

        const queue: Array<LinkData> = [];

        // Parse all links and determine if each is new or existing
        for (const link of links) {
            const parsed = decodeMagnetLink(link);
            if (parsed === null) continue;

            let existing: Torrent | undefined = undefined;
            if (parsed.hash !== "") {
                const torrent = serverData.torrents.find((t) => t.hashString === parsed.hash);
                if (torrent !== undefined) {
                    existing = torrent;
                }
            }

            queue.push({ link, magnetData: parsed, existingTorrent: existing });
        }

        if (queue.length === 0) return;

        let currentIndex = 0;

        const updateNotification = queue.length <= 1
            ? ""
            : notifications.show({
                message: t("modals.add.notifications.processingMagnetLinks", { current: 0, total: queue.length }),
                color: "blue",
                autoClose: false,
            });

        const processNextLink = () => {
            if (currentIndex >= queue.length) {
                // All links processed
                setMagnet("");
                if (updateNotification !== "") {
                    notifications.update({
                        id: updateNotification,
                        message: t("modals.add.notifications.processedMagnetLinks", { count: queue.length }),
                        color: "blue",
                        autoClose: true,
                    });
                }
                return;
            }

            if (updateNotification !== "") {
                notifications.update({
                    id: updateNotification,
                    message: t("modals.add.notifications.processingMagnetLinks", { current: currentIndex + 1, total: queue.length }),
                    color: "blue",
                    autoClose: false,
                });
            }

            const current = queue[currentIndex];
            if (current.existingTorrent === undefined) {
                // New torrent - add
                addMutation.mutate(
                    {
                        client,
                        url: current.link,
                        downloadDir: common.props.location.path,
                        labels: common.props.labels,
                        paused: !common.props.start,
                        sequential_download: common.props.sequential,
                        bandwidthPriority: common.props.priority,
                        canRename: false,
                    },
                    {
                        onSettled: () => {
                            currentIndex++;
                            processNextLink();
                        },
                    },
                );
            } else {
                // Existing torrent - add trackers
                mutateAddTrackers(
                    { torrentId: current.existingTorrent.id, trackers: current.magnetData?.trackers ?? [] },
                    {
                        onSuccess: () => {
                            notifications.show({
                                message: t("modals.add.notifications.trackersUpdated"),
                                color: "green",
                            });
                            currentIndex++;
                            processNextLink();
                        },
                        onError: (error) => {
                            console.error("Failed to add trackers:", error);
                            notifications.show({
                                title: t("modals.add.notifications.errorAddingTrackers"),
                                message: String(error),
                                color: "red",
                            });
                            currentIndex++;
                            processNextLink();
                        },
                    },
                );
            }
        };

        common.props.location.addPath(common.props.location.path);

        close();
        processNextLink();
    }, [client, serverData, common, addMutation, mutateAddTrackers, close, magnet, t]);

    const config = useContext(ConfigContext);
    const shouldOpen = !config.values.interface.skipAddDialog || typeof props.uri !== "string";
    useEffect(() => {
        // magnet state can be stale from a previous dialog session in this
        // commit; only auto-add once it has synced with the uri
        if (props.opened && !shouldOpen && magnet === props.uri) {
            onAdd();
        }
    }, [onAdd, props.opened, shouldOpen, magnet, props.uri]);

    const addDisabled = existingTorrent !== undefined && (magnetData?.trackers.length ?? 0) === 0;

    return <>
        {props.opened && shouldOpen
            && <HkModal
                opened={true}
                onClose={close}
                centered
                size="xl"
                styles={{ title: { flexGrow: 1 } }}
                title={<Flex w="100%" align="center" justify="space-between">
                    <span>{t("modals.add.titleMagnet")}</span>
                    {TAURI && <TabSwitchDropdown tabsRef={props.tabsRef} />}
                </Flex>}
            >
                <Divider my="sm" />
                <Textarea
                    label={t("modals.add.magnetLinks")}
                    w="100%"
                    value={magnet}
                    onChange={(e: React.ChangeEvent<HTMLTextAreaElement>) => { setMagnet(e.currentTarget.value); }}
                    onKeyDown={(e: React.KeyboardEvent<HTMLTextAreaElement>) => {
                        if (e.key === "Enter" && e.ctrlKey && !addDisabled) onAdd();
                    }}
                    error={existingTorrent === undefined
                        ? undefined
                        : t("modals.add.torrentAlreadyExists")}
                    data-autofocus
                    autoComplete="off"
                    autoCorrect="off"
                    autoCapitalize="off"
                    spellCheck="false"
                    autosize
                    minRows={magnetRows.min}
                    maxRows={magnetRows.max}
                />
                <AddCommon {...common.props} disabled={existingTorrent !== undefined} />
                <Divider my="sm" />
                <Group justify="center" gap="md">
                    <Button
                        onClick={onAdd}
                        variant="filled"
                        disabled={addDisabled}
                    >
                        {existingTorrent === undefined ? t("modals.add.add") : t("modals.add.addTrackers")}
                    </Button>
                    <Button onClick={props.close} variant="light">{t("modals.add.cancel")}</Button>
                </Group>
            </HkModal>}
    </>;
}

async function readLocalTorrent(file: File, errorMessage: string): Promise<string> {
    return await new Promise((resolve) => {
        const reader = new FileReader();
        reader.onloadend = () => {
            const b64 = (reader.result as string).match(/data:[^/]*\/[^;]*;base64,(.*)/)?.[1];
            if (b64 === undefined) {
                throw Error(errorMessage);
            }
            resolve(b64);
        };
        reader.readAsDataURL(file);
    });
}

function useTauriReadFile(
    props: AddCommonModalProps,
    torrentData: TorrentFileData[] | undefined,
    setTorrentData: React.Dispatch<React.SetStateAction<TorrentFileData[] | undefined>>,
) {
    const { t } = useTranslation();
    useEffect(() => {
        if (TAURI && props.opened && torrentData === undefined) {
            const readFile = async (path: string | string[] | null) => {
                if (path == null) {
                    return undefined;
                }
                if (Array.isArray(path)) {
                    return await Promise.all(path.map(
                        async (p) => await invoke<TorrentFileData>("read_file", { path: p })));
                }
                return [await invoke<TorrentFileData>("read_file", { path })];
            };

            let uri = props.uri;
            if (typeof uri === "string" && uri.startsWith("file://")) {
                uri = decodeURIComponent(uri.substring(7));
            }

            const pathPromise = typeof uri === "string"
                ? Promise.resolve(uri)
                : dialogOpen({
                    title: t("modals.add.selectTorrentFileDialog"),
                    filters: [{
                        name: t("modals.common.torrentFile"),
                        extensions: ["torrent"],
                    }],
                    multiple: true,
                });

            pathPromise.then(readFile)
                .then((torrentData) => {
                    setTorrentData(torrentData);
                    if (torrentData === undefined) {
                        props.close();
                    }
                }).catch((e) => {
                    notifications.show({
                        title: t("modals.add.notifications.errorReadingTorrent"),
                        message: String(e),
                        color: "red",
                    });
                    props.close();
                });
        }
    }, [props, setTorrentData, torrentData, t]);
}

function useWebappReadFile(
    props: AddCommonModalProps,
    filesInputRef: React.RefObject<HTMLInputElement>,
    close: () => void,
    setTorrentData: React.Dispatch<React.SetStateAction<TorrentFileData[] | undefined>>,
) {
    const { t } = useTranslation();
    useEffect(() => {
        if (!TAURI && props.opened) {
            if (props.uri === undefined) {
                if (filesInputRef.current != null) {
                    filesInputRef.current.value = "";
                    filesInputRef.current.click();
                }
                close();
            } else {
                const file = props.uri as File;
                readLocalTorrent(file, t("modals.add.notifications.errorReadingFile")).then((b64) => {
                    setTorrentData([{
                        torrentPath: "",
                        metadata: b64,
                        name: file.name,
                        hash: "",
                        files: null,
                        trackers: [],
                        length: 0,
                    }]);
                }).catch(() => {
                    notifications.show({
                        title: t("modals.add.notifications.errorReadingFile"),
                        message: file.name,
                        color: "red",
                    });
                    close();
                });
            }
        }
    }, [props.opened, props.uri, close, filesInputRef, setTorrentData, t]);
}

function useFilesInput(
    filesInputRef: React.RefObject<HTMLInputElement>,
    close: () => void,
    setTorrentData: React.Dispatch<TorrentFileData[] | undefined>,
) {
    const { t } = useTranslation();
    useEffect(() => {
        const input = filesInputRef.current;
        const fileInputListener = (e: Event) => {
            const element = e.target as HTMLInputElement;
            if (element.files == null) {
                close();
            } else {
                const files = [...element.files];
                Promise.all(files.map(async (file) => await readLocalTorrent(file, t("modals.add.notifications.errorReadingFile")))).then((filesData) => {
                    setTorrentData(filesData.map((b64, i) => ({
                        torrentPath: "",
                        metadata: b64,
                        name: files[i].name,
                        hash: "",
                        files: null,
                        trackers: [],
                        length: 0,
                    })));
                }).catch((e) => {
                    notifications.show({
                        title: t("modals.add.notifications.errorReadingFile"),
                        message: e,
                        color: "red",
                    });
                    close();
                });
            }
        };

        if (!TAURI) {
            input?.addEventListener("change", fileInputListener);
        }
        return () => {
            if (!TAURI) input?.removeEventListener("change", fileInputListener);
        };
    }, [close, filesInputRef, setTorrentData, t]);
}

interface TorrentFileData {
    torrentPath: string,
    metadata: string,
    name: string,
    hash: string,
    files: Array<{
        name: string,
        length: number,
    }> | null,
    trackers: string[],
    length: number,
}

export function AddTorrent(props: AddCommonModalProps) {
    const { t } = useTranslation();
    const config = useContext(ConfigContext);
    const serverData = useServerTorrentData();
    const common = useCommonProps(props.opened);
    const [torrentData, setTorrentData] = useState<TorrentFileData[]>();
    const [torrentName, setTorrentName] = useState("");
    const defaultTorrentName = useMemo(() => {
        if (torrentData === undefined || torrentData.length < 1) return "";
        return fileSystemSafeName(torrentData[0].name.replace(/\.torrent$/i, ""));
    }, [torrentData]);

    const existingTorrent = useMemo(() => {
        if (torrentData !== undefined && torrentData.length === 1) {
            return serverData.torrents.find((t) => t.hashString === torrentData[0].hash);
        }
        return undefined;
    }, [serverData.torrents, torrentData]);

    const { close } = props;

    const filesInputRef = useRef<HTMLInputElement>(null);

    useFilesInput(filesInputRef, close, setTorrentData);
    useWebappReadFile(props, filesInputRef, close, setTorrentData);
    useTauriReadFile(props, torrentData, setTorrentData);

    const fileTree = useMemo(() => new CachedFileTree(torrentData?.[0]?.hash ?? "", -1), [torrentData]);
    const [wantedSize, setWantedSize] = useState(0);

    const { data, refetch } = useFileTree("filetreebrief", fileTree);
    useEffect(() => {
        if (torrentData === undefined) return;

        if (torrentData.length === 1 && torrentData[0].files != null) {
            fileTree.parse(torrentData[0], true);
            setWantedSize(fileTree.getWantedSize());
            void refetch();
        } else {
            const totalSize = torrentData.reduce((total, { length }) => total + length, 0);
            setWantedSize(totalSize);
        }
    }, [torrentData, fileTree, refetch]);

    const unwantedHandler = useUnwantedFiles(fileTree, false);

    const onCheckboxChange = useCallback((entryPath: string, state: boolean) => {
        unwantedHandler(entryPath, state);
        setWantedSize(fileTree.getWantedSize());
    }, [fileTree, unwantedHandler]);

    const setAllWanted = useCallback((wanted: boolean) => {
        onCheckboxChange(fileTree.tree.fullpath, wanted);
        void refetch();
    }, [fileTree, onCheckboxChange, refetch]);

    const pathMutation = useMutateTorrentPath();

    const addMutation = useAddTorrent(
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        useCallback((response: any, vars: TorrentAddQueryParams) => {
            const duplicate = response.arguments["torrent-duplicate"];
            if (duplicate !== undefined) {
                notifications.show({
                    title: t("modals.add.notifications.torrentAlreadyExists"),
                    message: duplicate.name,
                    color: "green",
                });
            }
            const added = response.arguments["torrent-added"];
            if (added !== undefined) {
                notifications.show({
                    title: t("modals.add.notifications.torrentAdded"),
                    message: added.name,
                    color: "green",
                });

                const safeName = fileSystemSafeName(vars.name ?? "_");

                if (TAURI && vars.canRename && added.name != safeName) {
                    pathMutation.mutate(
                        {
                            client: vars.client,
                            torrentId: added.id,
                            path: added.name,
                            name: safeName,
                        },
                        {
                            onError: (e) => {
                                notifications.show({
                                    title: t("modals.add.notifications.errorRenamingTorrent"),
                                    message: String(e),
                                    color: "red",
                                });
                            },
                        });
                }
            }
            if (TAURI && config.values.app.deleteAdded && vars.filePath !== undefined) {
                void invoke("remove_file", { path: vars.filePath });
            }
        }, [config.values.app.deleteAdded, pathMutation, t]),
        useCallback((e) => {
            console.error("Failed to add torrent:", e);
            notifications.show({
                title: t("modals.add.notifications.errorAddingTorrent"),
                message: String(e),
                color: "red",
            });
        }, [t]),
    );
    const mutateAddTrackers = useTorrentAddTrackers();

    const client = useTransmissionClient();

    const onAdd = useCallback(() => {
        if (torrentData === undefined) return;

        common.onAdd();

        if (existingTorrent === undefined) {
            void Promise.all(torrentData.map(async (td) => {
                return await addMutation.mutateAsync(
                    {
                        client,
                        metainfo: td.metadata,
                        downloadDir: common.props.location.path,
                        labels: common.props.labels,
                        paused: !common.props.start,
                        sequential_download: common.props.sequential,
                        bandwidthPriority: common.props.priority,
                        unwanted: (td.files == null || torrentData.length > 1) ? undefined : fileTree.getUnwanted(),
                        canRename: torrentData.length == 1,
                        name: torrentName,
                        filePath: td.torrentPath,
                    },
                );
            }));

            common.props.location.addPath(common.props.location.path);
        } else {
            mutateAddTrackers(
                { torrentId: existingTorrent.id, trackers: torrentData[0].trackers },
                {
                    onSuccess: () => {
                        notifications.show({
                            message: t("modals.add.notifications.trackersUpdated"),
                            color: "green",
                        });
                    },
                    onSettled: () => {
                        if (TAURI && config.values.app.deleteAdded && torrentData[0].torrentPath !== undefined) {
                            void invoke("remove_file", { path: torrentData[0].torrentPath });
                        }
                    },
                },
            );
        }
        setTorrentData(undefined);
        close();
    }, [client, torrentData, torrentName, existingTorrent, close, common, addMutation, fileTree, mutateAddTrackers, config, t]);

    const shouldOpen = !config.values.interface.skipAddDialog && torrentData !== undefined;
    useEffect(() => {
        // torrentName state lags torrentData by one commit; only auto-add
        // once it has synced to the default name (same guard as AddMagnet)
        if (torrentData !== undefined && !shouldOpen && torrentName === defaultTorrentName) {
            onAdd();
        }
    }, [onAdd, torrentData, shouldOpen, torrentName, defaultTorrentName]);

    const modalClose = useCallback(() => {
        setTorrentData(undefined);
        close();
    }, [close]);

    useEffect(() => {
        setTorrentName(defaultTorrentName);
    }, [defaultTorrentName]);

    const torrentExists = existingTorrent !== undefined;

    const [fullScreen, toggleFullScreen] = useToggle();

    return (<>
        {!TAURI && <input
            ref={filesInputRef}
            type="file"
            accept=".torrent"
            multiple
            style={{ position: "absolute", top: "-20rem", zIndex: -1 }}
        />}
        {shouldOpen
            && <HkModal
                opened={true}
                onClose={modalClose}
                centered
                size="xl"
                fullScreen={fullScreen}
                styles={{
                    title: { flexGrow: 1 },
                    content: { display: fullScreen ? "flex" : "block", flexDirection: "column" },
                    body: { display: fullScreen ? "flex" : "block", flexDirection: "column", flexGrow: 1 },
                }}
                title={<Flex w="100%" align="center">
                    <span>{t("modals.add.title")}</span>
                    <Box className={classes.flexGrow} />
                    {TAURI && <>
                        <TabSwitchDropdown tabsRef={props.tabsRef} />
                        <ActionIcon
                            variant="subtle"
                            onClick={() => { toggleFullScreen(); }}
                            title={t(fullScreen ? "modals.add.exitFullScreen" : "modals.add.fullScreen")}
                            aria-label={t(fullScreen ? "modals.add.exitFullScreen" : "modals.add.fullScreen")}
                        >
                            {fullScreen ? <Icon.FullscreenExit /> : <Icon.ArrowsFullscreen />}
                        </ActionIcon>
                    </>}
                </Flex>}
            >
                <Divider my="sm" />
                {torrentExists
                    ? <Text c="red" fw="bold" fz="lg">{t("modals.add.torrentAlreadyExists")}</Text>
                    : <TextInput
                        aria-label={t("createTorrent.torrentName")}
                        disabled={!TAURI || torrentData.length > 1}
                        value={torrentName}
                        onChange={(e) => setTorrentName(e.target.value)}
                    />}
                <AddCommon {...common.props} disabled={torrentExists}>
                    {(wantedSize > 0 || torrentData[0].files != null)
                        && <Text>{bytesToHumanReadableStr(wantedSize)}</Text>}
                    {(torrentData.length > 1 || torrentData[0].files == null)
                        ? <></>
                        : <>
                            <Button
                                variant="subtle"
                                disabled={torrentExists}
                                onClick={() => { setAllWanted(true); }}
                                title={t("modals.add.markAllWanted")}
                            >
                                {t("modals.add.allWanted")}
                            </Button>
                            <Button
                                variant="subtle"
                                disabled={torrentExists}
                                onClick={() => { setAllWanted(false); }}
                                title={t("modals.add.markAllUnwanted")}
                            >
                                {t("modals.add.noneWanted")}
                            </Button>
                        </>}
                </AddCommon>
                {(torrentData.length > 1 || torrentData[0].files == null)
                    ? <></>
                    : <Box w="100%" h="15rem" className={classes.fileTreeContainer}>
                        <FileTreeTable
                            fileTree={fileTree}
                            data={data}
                            brief
                            onCheckboxChange={onCheckboxChange}
                        />
                    </Box>}
                <Divider my="sm" />
                <Group justify="center" gap="md">
                    <Button
                        onClick={onAdd}
                        variant="filled"
                        data-autofocus
                        disabled={torrentExists && torrentData[0].trackers.length === 0}
                    >
                        {!torrentExists ? t("modals.add.add") : t("modals.add.addTrackers")}
                    </Button>
                    <Button onClick={modalClose} variant="light">{t("modals.add.cancel")}</Button>
                </Group>
            </HkModal>}
    </>);
}
