export function WindowTitleBar() {
  if (window.platform !== 'darwin') return null

  return (
    <div
      aria-hidden="true"
      data-slot="window-title-bar"
      className="titlebar-drag-region fixed inset-x-0 top-0 z-30 h-(--titlebar-height) bg-(--ui-sidebar-background)"
    />
  )
}
