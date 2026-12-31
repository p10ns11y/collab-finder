export type DebugLog = (method: string, bytes: number) => void;

export const silentLog: DebugLog = () => {};

export const debugLog = (enabled: boolean): DebugLog => {
  if (!enabled) return silentLog;
  return (method, bytes) => {
    process.stderr.write(`method=${method} bytes=${bytes}\n`);
  };
};
