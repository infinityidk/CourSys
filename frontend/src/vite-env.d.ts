interface ImportMetaEnv {
    readonly APP_VERSION: string;
}

interface Window {
    ipc?: { postMessage: (message: string) => void }
}
