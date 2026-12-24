import { SidebarToggle } from '@/components/sidebar'

export function ChannelHeader({ name }: { name: string }) {
  return (
    <div className="flex items-center gap-2 p-(--inset-md)">
      <SidebarToggle />
      <h1 className="truncate text-sm font-medium">#{name}</h1>
    </div>
  )
}
