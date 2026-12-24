export declare const UPDATE_PUBLIC_KEYS: readonly string[];
export declare function signatureName(updateInfo: string): string;
export declare function requireUpdateKeys(keys: readonly string[]): void;
export declare function signUpdateInfo(name: string, bytes: Uint8Array, privateKey: string): string;
export declare function requireSignedUpdateInfo(name: string, bytes: Uint8Array, signature: string, keys: readonly string[]): void;
