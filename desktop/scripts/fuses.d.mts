export declare const SHIPPED_FUSES: Record<string, unknown>;
export declare const DRIVEN_FUSES: Record<string, unknown>;
export declare function applyFuses(electron: string, options?: { fuses?: Record<string, unknown>; adHocSign?: boolean }): Promise<void>;
export declare function assertFuses(electron: string, fuses?: Record<string, unknown>): Promise<void>;
