import type { JsonRpcMessage } from './policy.ts';

export type MessageHandler = (message: JsonRpcMessage) => void;
export type CloseHandler = () => void;

export interface AgentTransport {
  start(): Promise<void>;
  send(message: JsonRpcMessage): void;
  onMessage(handler: MessageHandler): void;
  onClose(handler: CloseHandler): void;
  close(): Promise<void>;
  killNow?(): void;
}
