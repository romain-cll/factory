import { readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { app, BrowserWindow, ipcMain, safeStorage } from 'electron'

async function readSecrets(): Promise<Record<string, string>> {
  try {
    const raw = await readFile(join(app.getPath('userData'), 'secrets.json'), 'utf8')
    return JSON.parse(raw) as Record<string, string>
  } catch {
    return {}
  }
}

ipcMain.handle('secrets:set', async (_e, key: string, value: string) => {
  const all = await readSecrets()
  all[key] = safeStorage.encryptString(value).toString('base64')
  await writeFile(join(app.getPath('userData'), 'secrets.json'), JSON.stringify(all))
})

ipcMain.handle('secrets:get', async (_e, key: string) => {
  const all = await readSecrets()
  const raw = all[key]
  if (!raw) return null
  return safeStorage.decryptString(Buffer.from(raw, 'base64'))
})

ipcMain.handle('secrets:delete', async (_e, key: string) => {
  const all = await readSecrets()
  delete all[key]
  await writeFile(join(app.getPath('userData'), 'secrets.json'), JSON.stringify(all))
})

function createWindow() {
  const win = new BrowserWindow({
    width: 1280,
    height: 800,
    ...(process.platform === 'darwin'
      ? {
          titleBarStyle: 'hidden' as const,
          titleBarOverlay: true,
          trafficLightPosition: { x: 4, y: 4 },
        }
      : {}),
    webPreferences: {
      preload: join(import.meta.dirname, '../preload/index.mjs'),
      sandbox: false,
    },
  })
  if (process.env.ELECTRON_RENDERER_URL) {
    void win.loadURL(process.env.ELECTRON_RENDERER_URL)
  } else {
    void win.loadFile(join(import.meta.dirname, '../renderer/index.html'))
  }
}

app.whenReady().then(() => {
  createWindow()
  app.on('activate', () => {
    if (BrowserWindow.getAllWindows().length === 0) createWindow()
  })
})

app.on('window-all-closed', () => {
  app.quit()
})

process.on('SIGTERM', () => app.quit())
process.on('SIGINT', () => app.quit())
