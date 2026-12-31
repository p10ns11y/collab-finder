export type DebugLog = (method: string, bytes: number) => void;
export type DecisionLog = (verdict: string, lane: string, reason: string) => void;

export const silentLog: DebugLog = () => {};
export const silentDecisionLog: DecisionLog = () => {};

export const debugLog = (enabled: boolean): DebugLog => {
  if (!enabled) return silentLog;
  return (method, bytes) => {
    process.stderr.write(`method=${method} bytes=${bytes}\n`);
  };
};

export const debugDecisionLog = (enabled: boolean): DecisionLog => {
  if (!enabled) return silentDecisionLog;
  return (verdict, lane, reason) => {
    process.stderr.write(`decision verdict=${verdict} lane=${lane} reason=${reason}\n`);
  };
};
