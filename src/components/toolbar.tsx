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

import { ActionIcon, Button, Flex, Kbd, Menu, TextInput, useComputedColorScheme } from "@mantine/core";
import debounce from "lodash-es/debounce";
import classes from "./toolbar.module.css";
import clsx from "clsx";
import React, { forwardRef, memo, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import * as Icon from "react-bootstrap-icons";
import PriorityIcon from "svg/icons/priority.svg";
import type { PriorityNumberType } from "rpc/transmission";
import { BandwidthPriority } from "rpc/transmission";
import { useTorrentAction, useMutateSession, useMutateTorrent } from "queries";
import { notifications } from "@mantine/notifications";
import type { TorrentActionMethodsType } from "rpc/client";
import type { ModalCallbacks } from "./modals/servermodals";
import type { HotkeyHandlers } from "hotkeys";
import { useHotkeysContext } from "hotkeys";
import { useHotkeys } from "@mantine/hooks";
import { modKeyString } from "trutil";
import { useServerSelectedTorrents } from "rpc/torrent";
import { ConfigContext } from "config";
import { useTranslation } from "react-i18next";

const { saveJsonFile, loadJsonFile } = await import(/* webpackChunkName: "taurishim" */"taurishim");

interface ToolbarButtonProps extends React.PropsWithChildren<React.ComponentPropsWithRef<"button">> {
    depressed?: boolean,
}

export const ToolbarButton = forwardRef<HTMLButtonElement, ToolbarButtonProps>(function ToolbarButton(
    { children, depressed, ...other }: ToolbarButtonProps, ref,
) {
    return (
        <Button
            variant="light"
            size="compact-sm"
            h="2.5rem"
            {...other}
            ref={ref}
            className={clsx(classes.toolbarButton, { [classes.toolbarButtonDepressed]: depressed })}
        >
            {children}
        </Button>
    );
});

interface ToolbarProps {
    setSearchTerms: (terms: string[]) => void,
    modals: React.RefObject<ModalCallbacks>,
    altSpeedMode: boolean,
    extra?: React.ReactNode,
    toggleFiltersPanel: () => void,
    toggleDetailsPanel: () => void,
    toggleMainSplit: () => void,
    toggleTabStrip: () => void,
}

function useButtonHandlers(
    props: ToolbarProps,
    altSpeedMode: boolean | undefined,
    setAltSpeedMode: React.Dispatch<boolean | undefined>,
) {
    const { t } = useTranslation();
    const serverSelected = useServerSelectedTorrents();
    const actionMutate = useTorrentAction();
    const { mutate: mutateTorrent } = useMutateTorrent();

    const handlers = useMemo(() => {
        const checkSelected = (action?: () => void) => {
            return () => {
                if (serverSelected.size > 0) action?.();
            };
        };
        const action = (method: TorrentActionMethodsType) => () => {
            actionMutate(
                {
                    method,
                    torrentIds: Array.from(serverSelected),
                },
                {
                    onError: (e) => {
                        console.error("Error running torrent update method", method, e);
                        notifications.show({
                            message: t("toolbar.notifications.errorUpdatingTorrent"),
                            color: "red",
                        });
                    },
                },
            );
        };
        const priority = (bandwidthPriority: PriorityNumberType) => () => {
            mutateTorrent(
                {
                    torrentIds: Array.from(serverSelected),
                    fields: { bandwidthPriority },
                },
                {
                    onSuccess: () => {
                        notifications.show({
                            message: t("toolbar.notifications.priorityUpdated"),
                            color: "green",
                        });
                    },
                    onError: (error) => {
                        notifications.show({
                            title: t("toolbar.notifications.failedToUpdatePriority"),
                            message: String(error),
                            color: "red",
                        });
                    },
                },
            );
        };

        return {
            start: checkSelected(action("torrent-start")),
            pause: checkSelected(action("torrent-stop")),
            remove: checkSelected(props.modals.current?.remove),
            removeWithData: checkSelected(props.modals.current?.removeWithData),
            queueDown: checkSelected(action("queue-move-down")),
            queueUp: checkSelected(action("queue-move-up")),
            move: checkSelected(props.modals.current?.move),
            setLabels: checkSelected(props.modals.current?.setLabels),
            setPriorityHigh: checkSelected(priority(BandwidthPriority.high)),
            setPriorityNormal: checkSelected(priority(BandwidthPriority.normal)),
            setPriorityLow: checkSelected(priority(BandwidthPriority.low)),
            daemonSettings: () => { props.modals.current?.daemonSettings(); },
        };
    }, [actionMutate, mutateTorrent, props.modals, serverSelected, t]);

    const sessionMutation = useMutateSession();

    const toggleAltSpeedMode = useCallback(() => {
        sessionMutation.mutate({ "alt-speed-enabled": altSpeedMode !== true }, {
            onError: (_, session) => {
                setAltSpeedMode(session["alt-speed-enabled"] !== true);
            },
        });
        setAltSpeedMode(altSpeedMode !== true);
    }, [altSpeedMode, sessionMutation, setAltSpeedMode]);

    const hk = useHotkeysContext();

    useEffect(() => {
        hk.handlers = { ...hk.handlers, ...handlers };
        return () => {
            Object.keys(handlers).forEach((k) => {
                hk.handlers[k as keyof HotkeyHandlers] = () => { };
            });
        };
    }, [hk, handlers]);

    return {
        ...handlers,
        toggleAltSpeedMode,
    };
}

function Toolbar(props: ToolbarProps) {
    const { t } = useTranslation();
    const config = useContext(ConfigContext);

    const debouncedSetSearchTerms = useMemo(
        () => debounce(props.setSearchTerms, 500, { trailing: true, leading: false }),
        [props.setSearchTerms]);

    const [altSpeedMode, setAltSpeedMode] = useState<boolean>();

    useEffect(() => {
        if (props.altSpeedMode !== undefined) setAltSpeedMode(props.altSpeedMode);
    }, [props.altSpeedMode]);

    const onSearchInput = useCallback((e: React.FormEvent<HTMLInputElement>) => {
        debouncedSetSearchTerms(
            e.currentTarget.value
                .split(" ")
                .map((s) => s.trim().toLowerCase())
                .filter((s) => s !== ""));
    }, [debouncedSetSearchTerms]);

    const [searchFocused, setSearchFocused] = useState(false);
    const searchPlaceholder = searchFocused
        ? t("toolbar.searchHint")
        : t("toolbar.searchPlaceholder", { hotkey: modKeyString() });

    const searchRef = useRef<HTMLInputElement>(null);

    const onSearchClear = useCallback(() => {
        if (searchRef.current != null) searchRef.current.value = "";
        props.setSearchTerms([]);
    }, [props]);

    const handlers = useButtonHandlers(props, altSpeedMode, setAltSpeedMode);

    const hk = useHotkeysContext();

    useEffect(() => {
        hk.handlers.focusSearch = () => searchRef.current?.focus();
        hk.handlers.addTorrent = () => props.modals.current?.addTorrent();
        hk.handlers.addMagnet = () => props.modals.current?.addMagnet();
        return () => {
            hk.handlers.focusSearch = () => { };
        };
    }, [hk, props.modals]);

    useHotkeys([
        ["mod + P", props.toggleMainSplit],
        ["mod + Y", props.toggleFiltersPanel],
        ["mod + I", props.toggleDetailsPanel],
        ["mod + [", props.toggleTabStrip],
    ]);

    const onSettingsExport = useCallback(() => {
        void saveJsonFile(config.getExportedInterfaceSettings(), "trguing-interface.json");
    }, [config]);

    const onSettingsImport = useCallback(async () => {
        try {
            const settings = await loadJsonFile();
            await config.tryMergeInterfaceSettings(JSON.parse(settings));
            window.location.reload();
        } catch (e) {
            let msg = "";
            if (typeof e === "string") {
                msg = e;
            } else if (e instanceof Error) {
                msg = e.message;
            }
            notifications.show({
                title: t("toolbar.notifications.errorImportingSettings"),
                message: msg,
                color: "red",
            });
        }
    }, [config, t]);

    const colorScheme = useComputedColorScheme();

    return (
        <Flex w="100%" align="stretch">
            <Button.Group mx="sm">
                <ToolbarButton
                    title={t("toolbar.addTorrentFile", { hotkey: `${modKeyString()} O` })}
                    onClick={() => { props.modals.current?.addTorrent(); }}
                >
                    <Icon.FileArrowDownFill size="1.5rem" color="var(--mantine-color-green-8)" />
                </ToolbarButton>
                <ToolbarButton
                    title={t("toolbar.addMagnetLink", { hotkey: `${modKeyString()} M` })}
                    onClick={() => { props.modals.current?.addMagnet(); }}
                >
                    <Icon.MagnetFill size="1.5rem" color="var(--mantine-color-green-8)" />
                </ToolbarButton>
            </Button.Group>

            <Button.Group mx="sm">
                <ToolbarButton
                    title={t("toolbar.startTorrent")}
                    onClick={handlers.start}
                >
                    <Icon.PlayCircleFill size="1.5rem" color="var(--mantine-color-blue-6)" />
                </ToolbarButton>
                <ToolbarButton
                    title={t("toolbar.pauseTorrent")}
                    onClick={handlers.pause}
                >
                    <Icon.PauseCircleFill size="1.5rem" color="var(--mantine-color-blue-6)" />
                </ToolbarButton>
                <ToolbarButton
                    title={t("toolbar.removeTorrent")}
                    onClick={handlers.remove}
                >
                    <Icon.XCircleFill size="1.5rem" color="var(--mantine-color-red-6)" />
                </ToolbarButton>
            </Button.Group>

            <Button.Group mx="sm">
                <ToolbarButton
                    title={t("toolbar.moveUpQueue")}
                    onClick={handlers.queueUp}
                >
                    <Icon.ArrowUpCircleFill size="1.5rem" color="var(--mantine-color-green-8)" />
                </ToolbarButton>
                <ToolbarButton
                    title={t("toolbar.moveDownQueue")}
                    onClick={handlers.queueDown}
                >
                    <Icon.ArrowDownCircleFill size="1.5rem" color="var(--mantine-color-green-8)" />
                </ToolbarButton>
            </Button.Group>

            <Button.Group mx="sm">
                <ToolbarButton
                    title={t("toolbar.moveTorrent")}
                    onClick={handlers.move}
                >
                    <Icon.FolderFill size="1.5rem" color="var(--mantine-color-yellow-4)" stroke="var(--mantine-color-yellow-5)" />
                </ToolbarButton>
                <ToolbarButton
                    title={t("toolbar.setLabels")}
                    onClick={handlers.setLabels}
                >
                    <Icon.TagsFill size="1.5rem" color="var(--mantine-color-blue-6)" />
                </ToolbarButton>

                <Menu
                    shadow="md"
                    width="10rem"
                    withinPortal
                    returnFocus
                    middlewares={{ shift: true, flip: false }}
                >
                    <Menu.Target>
                        <ToolbarButton title={t("toolbar.setPriority")}>
                            <PriorityIcon
                                width="1.5rem"
                                height="1.5rem"
                                fill={colorScheme === "light"
                                    ? "var(--mantine-color-yellow-6)"
                                    : "var(--mantine-color-yellow-4)"}
                            />
                        </ToolbarButton>
                    </Menu.Target>

                    <Menu.Dropdown>
                        <Menu.Item
                            leftSection={<Icon.CircleFill color="var(--mantine-color-orange-7)" />}
                            onClick={handlers.setPriorityHigh}
                            rightSection={<Kbd>{`${modKeyString()} H`}</Kbd>}
                        >
                            {t("toolbar.priorityHigh")}
                        </Menu.Item>
                        <Menu.Item
                            leftSection={<Icon.CircleFill color="var(--mantine-color-teal-9)" />}
                            onClick={handlers.setPriorityNormal}
                            rightSection={<Kbd>{`${modKeyString()} N`}</Kbd>}
                        >
                            {t("toolbar.priorityNormal")}
                        </Menu.Item>
                        <Menu.Item
                            leftSection={<Icon.CircleFill color="var(--mantine-color-yellow-6)" />}
                            onClick={handlers.setPriorityLow}
                            rightSection={<Kbd>{`${modKeyString()} L`}</Kbd>}
                        >
                            {t("toolbar.priorityLow")}
                        </Menu.Item>
                    </Menu.Dropdown>
                </Menu>
            </Button.Group>

            <ToolbarButton
                title={altSpeedMode === true ? t("toolbar.altSpeedOff") : t("toolbar.altSpeedOn")}
                onClick={handlers.toggleAltSpeedMode}
                depressed={altSpeedMode}
            >
                <Icon.Speedometer2 size="1.5rem" />
            </ToolbarButton>

            <TextInput
                ref={searchRef}
                mx="sm"
                leftSection={<Icon.Search size="1rem" />}
                placeholder={searchPlaceholder}
                rightSection={<ActionIcon variant="subtle" onClick={onSearchClear} title={t("toolbar.clearSearch")}>
                    <Icon.XLg size="1rem" color="var(--mantine-color-red-6)" />
                </ActionIcon>}
                onInput={onSearchInput}
                onFocus={() => setSearchFocused(true)}
                onBlur={() => setSearchFocused(false)}
                styles={{ root: { flexGrow: 1 }, input: { height: "auto" } }}
                autoComplete="off"
                autoCorrect="off"
                autoCapitalize="off"
                spellCheck="false"
            />

            <Menu
                shadow="md"
                width="12rem"
                withinPortal
                returnFocus
                middlewares={{ shift: true, flip: true }}
            >
                <Menu.Target>
                    <ToolbarButton title={t("toolbar.layoutMenu")}>
                        <Icon.Grid1x2Fill size="1.5rem" style={{ transform: "rotate(-90deg)" }} />
                    </ToolbarButton>
                </Menu.Target>

                <Menu.Dropdown>
                    <Menu.Item
                        onClick={props.toggleMainSplit}
                        rightSection={<Kbd>{`${modKeyString()} P`}</Kbd>}
                    >
                        {t("toolbar.changeLayout")}
                    </Menu.Item>
                    <Menu.Item
                        onClick={props.toggleFiltersPanel}
                        rightSection={<Kbd>{`${modKeyString()} Y`}</Kbd>}
                    >
                        {t("toolbar.toggleFilters")}
                    </Menu.Item>
                    <Menu.Item
                        onClick={props.toggleDetailsPanel}
                        rightSection={<Kbd>{`${modKeyString()} I`}</Kbd>}
                    >
                        {t("toolbar.toggleDetails")}
                    </Menu.Item>
                    {props.extra !== undefined
                        && <Menu.Item
                            onClick={props.toggleTabStrip}
                            rightSection={<Kbd>{`${modKeyString()} [`}</Kbd>}
                        >
                            {t("toolbar.toggleTabStrip")}
                        </Menu.Item>}
                    <Menu.Divider />
                    <Menu.Label>{t("toolbar.interfaceSettings")}</Menu.Label>
                    <Menu.Item onClick={onSettingsExport}>
                        {t("toolbar.exportSettings")}
                    </Menu.Item>
                    <Menu.Item onClick={() => { void onSettingsImport(); }}>
                        {t("toolbar.importSettings")}
                    </Menu.Item>
                </Menu.Dropdown>
            </Menu>

            <ToolbarButton
                title={t("toolbar.daemonSettings")}
                onClick={handlers.daemonSettings}
            >
                <Icon.Tools size="1.5rem" />
            </ToolbarButton>

            {props.extra}
        </Flex>
    );
}

export const MemoizedToolbar = memo(Toolbar) as typeof Toolbar;
