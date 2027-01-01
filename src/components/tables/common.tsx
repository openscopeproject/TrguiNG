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

import { ActionIcon, Box, Group, Menu, TextInput } from "@mantine/core";
import * as Icon from "react-bootstrap-icons";
import classes from "./common.module.css";
import type {
    Table, ColumnDef, ColumnSizingState,
    SortingState, VisibilityState, Row, Column, RowSelectionState,
    ColumnOrderState, AccessorKeyColumnDef, Header, HeaderGroup,
} from "@tanstack/react-table";
import {
    useReactTable, getCoreRowModel, getSortedRowModel, getExpandedRowModel, flexRender,
} from "@tanstack/react-table";
import type { Virtualizer } from "@tanstack/react-virtual";
import { useVirtualizer } from "@tanstack/react-virtual";
import { ContextMenu, useContextMenu } from "components/contextmenu";
import type { TableName } from "config";
import { ConfigContext } from "config";
import React, { memo, useReducer, useCallback, useContext, useEffect, useMemo, useRef, useState, useLayoutEffect } from "react";
import type { DropResult } from "react-beautiful-dnd";
import { DragDropContext, Draggable } from "react-beautiful-dnd";
import { StrictModeDroppable } from "components/strictmodedroppable";
import { eventHasModKey, hasEllipsis, reorderElements } from "trutil";
import { useFontSize } from "themehooks";
import { useTranslation } from "react-i18next";

const defaultColumn = {
    minSize: 30,
    size: 150,
    maxSize: 2000,
};

function useTable<TData>(
    tablename: TableName,
    columns: Array<ColumnDef<TData, unknown> | AccessorKeyColumnDef<TData>>,
    data: TData[],
    selected: string[],
    getRowId: (r: TData) => string,
    getSubRows?: (r: TData) => TData[],
    onVisibilityChange?: React.Dispatch<VisibilityState>,
): [
        Table<TData>,
        VisibilityState,
        (v: VisibilityState) => void,
        ColumnOrderState,
        (o: ColumnOrderState) => void,
        ColumnSizingState,
        SortingState,
        Set<string>,
    ] {
    const config = useContext(ConfigContext);

    const [columnVisibility, setColumnVisibility] =
        useState<VisibilityState>(config.getTableColumnVisibility(tablename));
    const [columnOrder, setColumnOrder] =
        useState<ColumnOrderState>(config.getTableColumnOrder(tablename));
    const [columnSizing, setColumnSizing] =
        useState<ColumnSizingState>(config.getTableColumnSizes(tablename));
    const [sorting, setSorting] =
        useState<SortingState>(config.getTableSortBy(tablename));
    const [rowSelection, setRowSelection] = useState<RowSelectionState>({});
    const [rowsWithSelectedDescendants, setRowsWithSelectedDescendants] =
        useState<Set<string>>(new Set());

    useEffect(() => {
        config.setTableColumnVisibility(tablename, columnVisibility);
        onVisibilityChange?.(columnVisibility);
    }, [config, columnVisibility, onVisibilityChange, tablename]);
    useEffect(() => {
        config.setTableColumnOrder(tablename, columnOrder);
    }, [config, columnOrder, tablename]);
    useEffect(() => {
        config.setTableColumnSizes(tablename, columnSizing);
    }, [config, columnSizing, tablename]);
    useEffect(() => {
        config.setTableSortBy(tablename, sorting);
    }, [config, sorting, tablename]);
    useEffect(() => {
        setRowSelection(Object.fromEntries(selected.map((id) => [id, true])));
    }, [selected]);

    const table = useReactTable<TData>({
        columns,
        data,
        defaultColumn,
        getRowId,
        enableExpanding: getSubRows !== undefined,
        getSubRows,
        enableHiding: true,
        onColumnVisibilityChange: setColumnVisibility,
        onColumnOrderChange: setColumnOrder,
        enableColumnResizing: true,
        columnResizeMode: "onChange",
        onColumnSizingChange: setColumnSizing,
        enableSorting: true,
        onSortingChange: setSorting,
        enableRowSelection: true,
        state: {
            columnVisibility,
            columnOrder,
            columnSizing,
            sorting,
            rowSelection,
        },
        getCoreRowModel: getCoreRowModel(),
        getExpandedRowModel: getExpandedRowModel(),
        getSortedRowModel: getSortedRowModel(),
    });

    useEffect(() => {
        if (columnOrder.length === 0) setColumnOrder(table.getAllLeafColumns().map((c) => c.id));
    }, [columnOrder, table]);

    useEffect(() => {
        if (!table.getCanSomeRowsExpand()) return;

        const newRowsWithSelectedDescendants = new Set<string>();

        const recurse = (row: Row<TData>): boolean => {
            if (rowSelection[row.id]) return true;

            let hasSelectedDescendant = false;
            row.subRows.forEach((subrow) => {
                if (recurse(subrow)) {
                    hasSelectedDescendant = true;
                }
            });

            if (hasSelectedDescendant) {
                newRowsWithSelectedDescendants.add(row.id);
                return true;
            }

            return false;
        };
        table.getCoreRowModel().rows.forEach(recurse);

        setRowsWithSelectedDescendants(newRowsWithSelectedDescendants);
    }, [table, rowSelection]);

    return [table, columnVisibility, setColumnVisibility, columnOrder, setColumnOrder, columnSizing, sorting, rowsWithSelectedDescendants];
}

interface HIDEvent {
    modKey: boolean,
    shiftKey: boolean,
    isRmb: boolean,
}

function useSelectHandler<TData>(
    table: Table<TData>,
    selectedReducer: TableSelectReducer,
    getRowId: (row: TData) => string,
    setCurrent?: (id: string) => void,
): [number, (event: HIDEvent, index: number, lastIndex: number) => void] {
    const [lastIndex, setLastIndex] = useState(-1);

    const onRowClick = useCallback((event: HIDEvent, index: number, lastIndex: number) => {
        const rows = table.getRowModel().rows;
        if (index < 0 || index >= rows.length) return;

        function genIds() {
            const minIndex = Math.min(index, lastIndex);
            const maxIndex = Math.max(index, lastIndex);
            const ids = [];
            for (let i = minIndex; i <= maxIndex; i++) {
                ids.push(getRowId(rows[i].original));
            }
            return ids;
        }

        if (event.shiftKey && event.modKey && lastIndex !== -1) {
            const ids = genIds();
            selectedReducer({ verb: "add", ids });
        } else if (event.shiftKey && lastIndex !== -1) {
            const ids = genIds();
            selectedReducer({ verb: "set", ids });
        } else if (event.modKey) {
            selectedReducer({ verb: "toggle", ids: [getRowId(rows[index].original)] });
        } else if (!event.isRmb || !rows[index].getIsSelected()) {
            selectedReducer({ verb: "set", ids: [getRowId(rows[index].original)] });
        }

        if (event.shiftKey) {
            document.getSelection()?.removeAllRanges();
        } else {
            setLastIndex(index);
        }
        if (setCurrent !== undefined) {
            setCurrent(getRowId(rows[index].original));
        }
    }, [getRowId, selectedReducer, setCurrent, table]);

    return [lastIndex, onRowClick];
}

// Keyboard focus is tracked by row id while browser focus stays on the table itself,
// rows can't hold it because they are unmounted when scrolled out of view.
function useFocusedRow<TData>(
    rows: Array<Row<TData>>,
): [number, React.Dispatch<React.SetStateAction<string | undefined>>] {
    const [focusedId, setFocusedId] = useState<string>();
    const prevRows = useRef(rows);

    const focusedIndex = useMemo(() => rows.findIndex((row) => row.id === focusedId), [rows, focusedId]);

    useLayoutEffect(() => {
        const prevIndex = focusedIndex === -1
            ? prevRows.current.findIndex((row) => row.id === focusedId)
            : -1;
        if (prevIndex !== -1) {
            // focused row has disappeared, switch to the next remaining one or to the previous if there is none
            const ids = new Set(rows.map((row) => row.id));
            const isRemaining = (row: Row<TData>) => ids.has(row.id);
            const newRow = prevRows.current.slice(prevIndex).find(isRemaining)
                ?? prevRows.current.slice(0, prevIndex).reverse().find(isRemaining);
            setFocusedId(newRow?.id);
        }
        prevRows.current = rows;
    }, [rows, focusedId, focusedIndex]);

    return [focusedIndex, setFocusedId];
}

function useTableVirtualizer(count: number): [React.MutableRefObject<HTMLElement | null>, number, Virtualizer<HTMLElement, Element>] {
    const parentRef = useRef<HTMLElement | null>(null);

    const { value: fontSize } = useFontSize();

    const rowHeight = Math.ceil(16 * fontSize * 1.6);

    const rowVirtualizer = useVirtualizer({
        count,
        getScrollElement: () => parentRef.current,
        overscan: 3,
        estimateSize: useCallback(() => rowHeight, [rowHeight]),
    });

    const { measure } = rowVirtualizer;

    useEffect(() => {
        measure();
    }, [rowHeight, measure]);

    return [parentRef, rowHeight, rowVirtualizer];
}

function useSynchronizedScroll(fromRef: React.MutableRefObject<HTMLElement | null>, toRef: React.MutableRefObject<HTMLElement | null>): [
    (node: HTMLElement | null) => void,
    (node: HTMLElement | null) => void,
    () => void,
] {
    const syncScroll = useCallback(() => {
        if (fromRef.current == null || toRef.current == null) return;
        toRef.current.style.translate = `${-fromRef.current.scrollLeft}px`;
    }, [fromRef, toRef]);

    const toRefProxy = useCallback((node: HTMLElement | null) => {
        toRef.current = node;
        syncScroll();
    }, [syncScroll, toRef]);

    const fromRefProxy = useCallback((node: HTMLElement | null) => {
        fromRef.current = node;
        syncScroll();
    }, [syncScroll, fromRef]);

    return [fromRefProxy, toRefProxy, syncScroll];
}

export type TableSelectReducer = React.Dispatch<{ verb: "add" | "set" | "toggle", ids: string[] }>;

export function useStandardSelect(): [string[], TableSelectReducer] {
    const [selected, selectedReducer] = useReducer(
        (old: string[], action: { verb: "add" | "set" | "toggle", ids: string[] }) => {
            if (action.verb === "set") return action.ids;
            if (action.verb === "toggle") {
                const newset = new Set(old);
                action.ids.forEach((id) => {
                    if (newset.has(id)) newset.delete(id);
                    else newset.add(id);
                });
                return Array.from(newset);
            } else {
                const newset = new Set(old);
                action.ids.forEach((id) => newset.add(id));
                return Array.from(newset);
            }
        }, []);

    return [selected, selectedReducer];
}

function InnerRow<TData>(props: {
    row: Row<TData>,
    expanded: boolean | undefined,
    columnSizing: ColumnSizingState,
    columnVisibility: VisibilityState,
    columnOrder: ColumnOrderState,
}) {
    return <>
        {props.row.getVisibleCells().map((cell) => {
            return (
                <div key={cell.id} className="td" style={{ width: cell.column.getSize() }}>
                    {flexRender(cell.column.columnDef.cell, cell.getContext())}
                </div>
            );
        })}
    </>;
}

const MemoizedInnerRow = memo(InnerRow, (prev, next) => {
    return (
        prev.row.original === next.row.original
        && prev.expanded === next.expanded
        && prev.columnSizing === next.columnSizing
        && prev.columnVisibility === next.columnVisibility
        && prev.columnOrder === next.columnOrder
    );
}) as typeof InnerRow;

const RowSelectedContext = React.createContext<boolean>(false);

export function useRowSelected() {
    return useContext(RowSelectedContext);
}

interface RowActions {
    // set by the row's name field if it can be renamed
    renameHandler: React.MutableRefObject<(() => void) | undefined>,
    focusTable: () => void,
    onRowIdChange: (newId: string) => void,
}

const RowActionsContext = React.createContext<RowActions>({
    renameHandler: { current: undefined },
    focusTable: () => { },
    onRowIdChange: () => { },
});

export function useRowActions() {
    return useContext(RowActionsContext);
}

function TableRow<TData>(props: {
    row: Row<TData>,
    selected: boolean,
    focused: boolean,
    renameRequested: boolean,
    descendantSelected: boolean,
    expanded: boolean,
    index: number,
    start: number,
    lastIndex: number,
    onRowClick: (e: HIDEvent, i: number, li: number) => void,
    onRowDoubleClick?: (row: TData) => void,
    setFocusedId: React.Dispatch<React.SetStateAction<string | undefined>>,
    onRenameHandled: () => void,
    focusTable: () => void,
    height: number,
    columnSizing: ColumnSizingState,
    columnVisibility: VisibilityState,
    columnOrder: ColumnOrderState,
}) {
    const { onRowDoubleClick: propsDblClick, row } = props;
    const onRowDoubleClick = useCallback(() => {
        if (propsDblClick !== undefined) {
            propsDblClick(row.original);
        }
    }, [propsDblClick, row.original]);

    const { onRowClick, index, lastIndex } = props;

    const onMouseEvent = useCallback((e: React.MouseEvent<HTMLDivElement>) => {
        onRowClick({
            modKey: eventHasModKey(e),
            shiftKey: e.shiftKey,
            isRmb: e.button === 2,
        }, index, lastIndex);
    }, [index, lastIndex, onRowClick]);

    const ref = useRef<HTMLDivElement>(null);
    const renameHandler = useRef<() => void>();

    const { setFocusedId, renameRequested, onRenameHandled, focusTable } = props;
    const rowId = row.id;

    const onMouseDown = useCallback(() => {
        setFocusedId(rowId);
    }, [rowId, setFocusedId]);

    useLayoutEffect(() => {
        if (!renameRequested) return;
        renameHandler.current?.();
        onRenameHandled();
    }, [renameRequested, onRenameHandled]);

    useLayoutEffect(() => {
        const element = ref.current;
        return () => {
            // keep keyboard working if the row goes away with a focused input or checkbox
            if (element?.contains(document.activeElement) === true) focusTable();
        };
    }, [focusTable]);

    const rowActions = useMemo<RowActions>(() => ({
        renameHandler,
        focusTable,
        onRowIdChange: (newId) => { setFocusedId((id) => id === rowId ? newId : id); },
    }), [focusTable, rowId, setFocusedId]);

    return (
        <div
            ref={ref}
            className={`tr${props.selected ? " selected" : props.descendantSelected ? " descendant-selected" : ""}${props.focused ? " focused" : ""}`}
            style={{ height: `${props.height}px`, transform: `translateY(${props.start}px)` }}
            onMouseDown={onMouseDown}
            onClick={onMouseEvent}
            onContextMenu={onMouseEvent}
            onDoubleClick={onRowDoubleClick}
        >
            <RowSelectedContext.Provider value={props.selected}>
                <RowActionsContext.Provider value={rowActions}>
                    <MemoizedInnerRow {...props} />
                </RowActionsContext.Provider>
            </RowSelectedContext.Provider>
        </div>
    );
}

const MemoizedTableRow = memo(TableRow) as typeof TableRow;

function HeaderRow<TData>(
    { headerGroup, height, resizerOffset, columnVisibility, setColumnVisibility, columnOrder, setColumnOrder, columns }: {
        headerGroup: HeaderGroup<TData>,
        height: number,
        resizerOffset: number | null,
        columnVisibility: VisibilityState,
        setColumnVisibility: (v: VisibilityState) => void,
        columnOrder: ColumnOrderState,
        setColumnOrder: (s: ColumnOrderState) => void,
        columns: Array<Column<TData, unknown>>,
    },
) {
    const [info, setInfo, handler] = useContextMenu();

    const onColumnMenuItemClick = useCallback((value: string, checked: boolean) => {
        setColumnVisibility({ ...columnVisibility, [value]: checked });
    }, [columnVisibility, setColumnVisibility]);

    const columnIds = useMemo(() => columns.map((c) => c.id), [columns]);

    const onDragEnd = useCallback((result: DropResult) => {
        if (result.destination != null) {
            // sanitize columnOrder in case there are non-existing columns
            // (can happen with bad config)
            let newOrder = columnOrder.filter((f) => columnIds.includes(f));
            columnIds.forEach((f) => {
                if (!newOrder.includes(f)) newOrder.push(f);
            });
            // reorder
            newOrder = reorderElements(newOrder, result.source.index, result.destination.index);
            setColumnOrder(newOrder);
        }
    }, [columnIds, columnOrder, setColumnOrder]);

    return (
        <Box className="tr" onContextMenu={handler} h={`${height}px`}>
            <ContextMenu
                contextMenuInfo={info}
                setContextMenuInfo={setInfo}
                closeOnItemClick={false}
                autosize
            >
                <DragDropContext onDragEnd={onDragEnd}>
                    <StrictModeDroppable droppableId="tableheadercontextmenu">
                        {(provided) => (
                            <div ref={provided.innerRef} {...provided.droppableProps}>
                                {columns.map((column, index) => {
                                    const visible = !(column.id in columnVisibility) || columnVisibility[column.id];
                                    return (
                                        <Draggable draggableId={column.id} index={index} key={column.id}>
                                            {(provided) => (
                                                <Group ref={provided.innerRef} {...provided.draggableProps} wrap="nowrap">
                                                    <Menu.Item
                                                        leftSection={column.id === "name"
                                                            ? <Icon.Lock size="1rem" />
                                                            : visible ? <Icon.Check size="1rem" /> : <Box miw="1rem" />}
                                                        onClick={() => {
                                                            if (column.id !== "name") {
                                                                onColumnMenuItemClick(column.id, !visible);
                                                            }
                                                        }}
                                                    >
                                                        {column.columnDef.header as string}
                                                    </Menu.Item>
                                                    <div {...provided.dragHandleProps}>
                                                        <Icon.GripVertical size="12" />
                                                    </div>
                                                </Group>
                                            )}
                                        </Draggable>
                                    );
                                })}
                                {provided.placeholder}
                            </div>
                        )}
                    </StrictModeDroppable>
                </DragDropContext>
            </ContextMenu>
            {headerGroup.headers.map((header) => (
                <HeaderCell key={header.id} header={header} resizerOffset={resizerOffset} />))}
        </Box>
    );
}

const MemoizedHeaderRow = memo(HeaderRow) as typeof HeaderRow;

function HeaderCell<TData>({ header, resizerOffset }: { header: Header<TData, unknown>, resizerOffset: number | null }) {
    return (
        <div
            className="th"
            style={{ width: header.getSize() }}
        >
            <div onClick={header.column.getToggleSortingHandler()} style={{ flexGrow: 1 }}>
                <span>
                    {header.column.getIsSorted() !== false
                        ? header.column.getIsSorted() === "desc"
                            ? "▼ "
                            : "▲ "
                        : ""}
                </span>
                {flexRender(
                    header.column.columnDef.header,
                    header.getContext())}
            </div>
            <div {...{
                onMouseDown: header.getResizeHandler(),
                onTouchStart: header.getResizeHandler(),
                className: `resizer ${header.column.getIsResizing() ? "isResizing" : ""}`,
            }}
            >
                {resizerOffset != null && <div className="resizer-guide" />}
            </div>
        </div>
    );
}

export interface TrguiTableRef {
    setExpanded: (state: boolean) => void,
}

export function TrguiTable<TData>(props: {
    tablename: TableName,
    tableRef?: React.MutableRefObject<TrguiTableRef | undefined>,
    columns: Array<ColumnDef<TData, unknown>>,
    data: TData[],
    selected: string[],
    getRowId: (r: TData) => string,
    getSubRows?: (r: TData) => TData[],
    selectedReducer: TableSelectReducer,
    setCurrent?: (id: string) => void,
    onRowDoubleClick?: (row: TData) => void,
    onVisibilityChange?: React.Dispatch<VisibilityState>,
    scrollToRow?: { id: string },
}) {
    const [table, columnVisibility, setColumnVisibility, columnOrder, setColumnOrder, columnSizing, sorting, rowsWithSelectedDescendants] =
        useTable(props.tablename, props.columns, props.data, props.selected, props.getRowId, props.getSubRows, props.onVisibilityChange);

    if (props.tableRef !== undefined) {
        props.tableRef.current = {
            setExpanded: table.toggleAllRowsExpanded,
        };
    }

    const [lastIndex, onRowClick] = useSelectHandler(
        table, props.selectedReducer, props.getRowId, props.setCurrent);

    const { rows } = table.getRowModel();
    const [parentRef, rowHeight, virtualizer] = useTableVirtualizer(rows.length);
    const [focusedIndex, setFocusedId] = useFocusedRow(rows);
    const [renameRequestId, setRenameRequestId] = useState<string>();

    const onRenameHandled = useCallback(() => {
        setRenameRequestId(undefined);
    }, []);

    const focusTable = useCallback(() => {
        parentRef.current?.focus({ preventScroll: true });
    }, [parentRef]);

    const scrollRowIntoView = useCallback((index: number) => {
        // virtualizer.scrollToIndex() can leave the row under the horizontal scrollbar
        const container = parentRef.current;
        if (container === null) return;
        const top = index * rowHeight;
        const bottom = top + rowHeight;
        if (top < container.scrollTop) {
            container.scrollTop = top;
        } else if (bottom > container.scrollTop + container.clientHeight) {
            container.scrollTop = bottom - container.clientHeight;
        }
    }, [parentRef, rowHeight]);

    const onKeyDown = useCallback((e: React.KeyboardEvent<HTMLElement>) => {
        const focusedRow = focusedIndex === -1 ? undefined : rows[focusedIndex];
        let newIndex = focusedIndex;
        if (e.key === "ArrowDown") {
            newIndex += 1;
        } else if (e.key === "ArrowUp") {
            newIndex -= 1;
        } else if (e.key === "Home") {
            newIndex = 0;
        } else if (e.key === "End") {
            newIndex = rows.length - 1;
        } else {
            if (e.key === "F2" && focusedRow !== undefined) {
                scrollRowIntoView(focusedIndex);
                setRenameRequestId(focusedRow.id);
            } else if ((e.key === "ArrowLeft" || e.key === "ArrowRight") && focusedRow?.getCanExpand() === true) {
                focusedRow.toggleExpanded(e.key === "ArrowRight");
            }
            return;
        }
        e.preventDefault();
        if (newIndex < 0 || newIndex >= rows.length) return;
        focusTable();
        setFocusedId(rows[newIndex].id);
        scrollRowIntoView(newIndex);
        onRowClick({
            modKey: eventHasModKey(e),
            shiftKey: e.shiftKey,
            isRmb: false,
        }, newIndex, lastIndex);
    }, [focusTable, focusedIndex, lastIndex, onRowClick, rows, scrollRowIntoView, setFocusedId]);

    const onContextMenu = useCallback((e: React.MouseEvent<HTMLElement>) => {
        // Context menu key sends the event to the table, pass it on to the focused row.
        // Right click and ctrl + click on the empty space are not affected.
        if (e.target !== e.currentTarget || e.button === 2 || e.ctrlKey) return;
        const element = e.currentTarget.querySelector(".tr.focused");
        if (element === null) return;
        e.preventDefault();
        e.stopPropagation();
        element.dispatchEvent(new MouseEvent("contextmenu", {
            bubbles: true,
            cancelable: true,
            button: 2,
            clientX: e.currentTarget.getBoundingClientRect().left,
            clientY: element.getBoundingClientRect().bottom,
        }));
    }, []);

    const scrollToId = useMemo(() => {
        return table.getRowModel().rows.findIndex(
            (row) => props.getRowId(row.original) === props.scrollToRow?.id);
    }, [props, table]);

    useEffect(() => {
        if (scrollToId >= 0) {
            virtualizer.scrollToIndex(scrollToId, { align: "auto" });
        }
    }, [scrollToId, virtualizer]);

    const width = table.getTotalSize();

    const headerRef = useRef<HTMLElement | null>(null);
    const [parentRefProxy, headerRefProxy, syncHeaderScroll] = useSynchronizedScroll(parentRef, headerRef);

    return (
        <div className="torrent-table-container">
            <Box
                ref={headerRefProxy}
                className={classes.tableHeaderContainer}
                style={{
                    height: `${rowHeight}px`,
                    width: `${width}px`,
                }}
            >
                {table.getHeaderGroups().map((headerGroup) => (
                    <MemoizedHeaderRow
                        key={headerGroup.id}
                        {...{
                            headerGroup,
                            height: rowHeight,
                            resizerOffset: table.getState().columnSizingInfo.deltaOffset,
                            columnVisibility,
                            setColumnVisibility,
                            columnOrder,
                            setColumnOrder,
                            sorting,
                            columns: table.getAllLeafColumns(),
                        }}
                    />
                ))}
            </Box>
            <div
                ref={parentRefProxy}
                className="torrent-table-rows"
                onScroll={syncHeaderScroll}
                onKeyDown={onKeyDown}
                onContextMenu={onContextMenu}
                tabIndex={-1}
            >
                <div
                    className="torrent-table"
                    style={{ height: `${virtualizer.getTotalSize()}px`, width: `${width}px` }}
                >
                    {virtualizer.getVirtualItems()
                        // drop first row if it is odd one to keep nth-child(odd) selector
                        // stable this prevents flickering row background on scroll
                        .filter((virtualRow, virtualIndex) => (virtualIndex !== 0 || virtualRow.index % 2 === 0))
                        .map((virtualRow) => {
                            const row = rows[virtualRow.index];
                            return <MemoizedTableRow<TData>
                                key={props.getRowId(row.original)}
                                {...{
                                    row,
                                    selected: row.getIsSelected(),
                                    descendantSelected: rowsWithSelectedDescendants.has(row.id),
                                    focused: virtualRow.index === focusedIndex,
                                    renameRequested: row.id === renameRequestId,
                                    expanded: row.getIsExpanded(),
                                    index: virtualRow.index,
                                    lastIndex,
                                    start: virtualRow.start,
                                    onRowClick,
                                    onRowDoubleClick: props.onRowDoubleClick,
                                    setFocusedId,
                                    onRenameHandled,
                                    focusTable,
                                    height: rowHeight,
                                    columnSizing,
                                    columnVisibility,
                                    columnOrder,
                                }}
                            />;
                        })}
                </div>
            </div>
        </div>
    );
}

interface EditableNameFieldProps extends React.PropsWithChildren {
    currentName: string,
    onUpdate?: (newName: string, onStart: () => void, onEnd: () => void) => void,
    extensionLength?: number,
}

export function EditableNameField(props: EditableNameFieldProps) {
    const textRef = useRef<HTMLInputElement>(null);
    const { t } = useTranslation();

    const [newName, setNewName] = useState("");
    const [isHover, setHover] = useState(false);
    const [isRenaming, setRenaming] = useState(false);
    const { renameHandler: rowRenameHandler, focusTable } = useRowActions();

    const renameHandler = useCallback((e?: React.MouseEvent) => {
        e?.stopPropagation();
        setRenaming(true);
        setNewName(props.currentName.split("/").pop() ?? "");
    }, [props.currentName]);

    const canRename = props.onUpdate !== undefined;

    useLayoutEffect(() => {
        rowRenameHandler.current = canRename ? renameHandler : undefined;
        return () => {
            rowRenameHandler.current = undefined;
        };
    }, [canRename, renameHandler, rowRenameHandler]);

    const endRenaming = useCallback(() => {
        // return focus to the table unless user has already moved it elsewhere
        if (textRef.current !== null && document.activeElement === textRef.current) focusTable();
        setRenaming(false);
    }, [focusTable]);

    const innerRef = useRef<HTMLDivElement>(null);
    const [showNameTooltip, setShowNameTooltip] = useState(false);

    useLayoutEffect(() => {
        if (innerRef.current != null) {
            setShowNameTooltip(hasEllipsis(innerRef.current));
        }
    }, [isHover, isRenaming]);

    const onTextKeyDown = useCallback((event: React.KeyboardEvent<HTMLInputElement>) => {
        // keys pressed while editing should not reach the table
        event.stopPropagation();
        if (event.key === "Enter") {
            props.onUpdate?.(
                newName,
                () => {
                    if (textRef.current != null) textRef.current.readOnly = true;
                },
                endRenaming);
        }
        if (event.key === "Escape") endRenaming();
    }, [endRenaming, newName, props]);

    useEffect(() => {
        if (isRenaming && textRef.current != null) {
            textRef.current.focus();
            textRef.current.setSelectionRange(0, props.currentName.length - (props.extensionLength ?? 0));
        }
    }, [isRenaming, props.currentName, props.extensionLength]);

    return (
        <Box
            onMouseEnter={() => { setHover(true); }}
            onMouseLeave={() => { setHover(false); }}
            className={classes.editableNameContainer}
        >
            {props.children}
            {isRenaming
                ? <TextInput
                    ref={textRef}
                    value={newName}
                    classNames={{
                        root: classes.editableNameRoot,
                        input: classes.editableNameInput,
                    }}
                    onChange={(e) => { setNewName(e.target.value); }}
                    onBlur={() => { setRenaming(false); }}
                    onKeyDown={onTextKeyDown}
                    onClick={(e) => { e.stopPropagation(); }}
                    onDoubleClick={(e) => { e.stopPropagation(); }}
                    autoCorrect="off"
                    autoCapitalize="off"
                    spellCheck="false"
                />
                : <Box
                    ref={innerRef}
                    pl="xs"
                    style={{ flexGrow: 1, textOverflow: "ellipsis", overflow: "hidden" }}
                    title={showNameTooltip ? props.currentName : undefined}
                >
                    {props.currentName}
                </Box>}
            {isHover && !isRenaming && canRename
                ? <ActionIcon
                    variant="subtle"
                    onClick={renameHandler}
                    title={t("tables.rename")}
                    className={classes.actionIcon}
                >
                    <Icon.InputCursorText size="1rem" />
                </ActionIcon>
                : <></>}
        </Box>
    );
}
