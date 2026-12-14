import { type ReactNode, useMemo, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Icon } from '@/components/ui/icon'
import { SortAscIcon, SortDescIcon, UnfoldIcon } from '@/components/ui/icons'
import { cn } from '@/lib/utils'

export type DataTableColumn<Row> = {
  key: string
  header: ReactNode
  cell: (row: Row) => ReactNode
  sortValue?: (row: Row) => string | number
  align?: 'start' | 'end'
  className?: string
}

type SortDirection = 'asc' | 'desc'

type SortState = { key: string; direction: SortDirection }

type DataTableProps<Row> = {
  label: string
  columns: [DataTableColumn<Row>, ...DataTableColumn<Row>[]]
  rows: Row[] | undefined
  getRowId: (row: Row) => string
  defaultSort?: SortState
  empty: ReactNode
  loading: ReactNode
  className?: string
}

const ariaSort = (direction: SortDirection) =>
  direction === 'asc' ? ('ascending' as const) : ('descending' as const)

export function DataTable<Row>({
  label,
  columns,
  rows,
  getRowId,
  defaultSort,
  empty,
  loading,
  className,
}: DataTableProps<Row>) {
  const [sort, setSort] = useState<SortState | undefined>(defaultSort)

  const ordered = useMemo(() => {
    const list = rows ?? []
    if (!sort) return list
    const sortValue = columns.find((column) => column.key === sort.key)?.sortValue
    if (!sortValue) return list
    const sign = sort.direction === 'asc' ? 1 : -1
    return [...list].sort((left, right) => {
      const a = sortValue(left)
      const b = sortValue(right)
      if (a === b) return 0
      return a < b ? -sign : sign
    })
  }, [rows, sort, columns])

  const toggle = (key: string) =>
    setSort((current) =>
      current?.key === key
        ? { key, direction: current.direction === 'asc' ? 'desc' : 'asc' }
        : { key, direction: 'asc' },
    )

  const align = (column: DataTableColumn<Row>) => (column.align === 'end' ? 'end' : 'start')

  return (
    <div className={cn(`min-h-0 flex-1 overflow-auto`, className)}>
      <table aria-label={label} className="w-full border-collapse text-sm">
        <thead className="sticky top-0 bg-background">
          <tr className="border-b border-border">
            {columns.map((column) => {
              const active = sort?.key === column.key
              const direction = sort?.direction ?? 'asc'
              return (
                <th
                  key={column.key}
                  scope="col"
                  aria-sort={column.sortValue ? (active ? ariaSort(direction) : 'none') : undefined}
                  className={cn(
                    `px-(--inset-sm) py-1 text-left font-medium text-faint-foreground`,
                    column.className,
                  )}
                >
                  {column.sortValue ? (
                    <span className={cn(`flex`, align(column) === 'end' ? `justify-end` : `justify-start`)}>
                      <Button variant="ghost" size="sm" onClick={() => toggle(column.key)}>
                        {column.header}
                        <Icon
                          icon={
                            active
                              ? direction === 'asc'
                                ? SortAscIcon
                                : SortDescIcon
                              : UnfoldIcon
                          }
                          size="xs"
                          className={active ? `text-foreground` : `text-faint-foreground`}
                        />
                      </Button>
                    </span>
                  ) : (
                    <span className="flex p-1">{column.header}</span>
                  )}
                </th>
              )
            })}
          </tr>
        </thead>
        <tbody>
          {rows === undefined || ordered.length === 0 ? (
            <tr>
              <td
                colSpan={columns.length}
                className="px-(--inset-md) py-(--inset-lg) text-center text-sm text-faint-foreground"
              >
                {rows === undefined ? loading : empty}
              </td>
            </tr>
          ) : (
            ordered.map((row) => (
              <tr key={getRowId(row)} className="border-b border-border hover:bg-foreground/10">
                {columns.map((column) => (
                  <td
                    key={column.key}
                    className={cn(
                      `px-(--inset-md) py-(--inset-sm) text-foreground`,
                      align(column) === 'end' ? `text-right` : `text-left`,
                      column.className,
                    )}
                  >
                    {column.cell(row)}
                  </td>
                ))}
              </tr>
            ))
          )}
        </tbody>
      </table>
    </div>
  )
}
