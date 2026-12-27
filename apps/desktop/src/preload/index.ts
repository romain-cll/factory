import { contextBridge, ipcRenderer } from 'electron'

contextBridge.exposeInMainWorld('platform', process.platform)

contextBridge.exposeInMainWorld('secrets', {
  get: (key: string) => ipcRenderer.invoke('secrets:get', key) as Promise<string | null>,
  set: (key: string, value: string) => ipcRenderer.invoke('secrets:set', key, value) as Promise<void>,
  delete: (key: string) => ipcRenderer.invoke('secrets:delete', key) as Promise<void>,
})
