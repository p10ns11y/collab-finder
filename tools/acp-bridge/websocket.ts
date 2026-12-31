import { createHash } from 'node:crypto';
import type { IncomingMessage } from 'node:http';
import type { Duplex } from 'node:stream';

const GUID = '258EAFA5-E914-47DA-95CA-C5AB0DC85B11';

export type WsHandlers = {
  onText: (text: string) => void;
  onClose: () => void;
};

export const rejectUpgrade = (socket: Duplex, status: number, reason: string): void => {
  socket.write(`HTTP/1.1 ${status} ${reason}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n`);
  socket.end();
};

export const acceptUpgrade = (req: IncomingMessage, socket: Duplex): void => {
  const key = req.headers['sec-websocket-key'];
  if (typeof key !== 'string') {
    rejectUpgrade(socket, 400, 'Bad Request');
    return;
  }
  const accept = createHash('sha1').update(key + GUID).digest('base64');
  socket.write(
    'HTTP/1.1 101 Switching Protocols\r\n' +
      'Upgrade: websocket\r\n' +
      'Connection: Upgrade\r\n' +
      `Sec-WebSocket-Accept: ${accept}\r\n` +
      '\r\n',
  );
};

export class WsConnection {
  readonly #socket: Duplex;
  readonly #handlers: WsHandlers;
  #buffer = Buffer.alloc(0);
  #closed = false;

  constructor(socket: Duplex, handlers: WsHandlers) {
    this.#socket = socket;
    this.#handlers = handlers;
    socket.on('data', (chunk: Buffer | string) => this.#read(typeof chunk === 'string' ? Buffer.from(chunk) : chunk));
    socket.on('close', () => this.#finish());
    socket.on('error', () => this.#finish());
  }

  sendText(text: string): void {
    if (this.#closed) return;
    this.#socket.write(encodeFrame(0x1, Buffer.from(text, 'utf8')));
  }

  close(code = 1000, reason = ''): void {
    if (this.#closed) return;
    const reasonBytes = Buffer.from(reason, 'utf8');
    const payload = Buffer.alloc(2 + reasonBytes.length);
    payload.writeUInt16BE(code, 0);
    reasonBytes.copy(payload, 2);
    this.#socket.write(encodeFrame(0x8, payload));
    this.#socket.end();
    this.#finish();
  }

  #read(chunk: Buffer): void {
    this.#buffer = Buffer.concat([this.#buffer, chunk]);
    while (this.#buffer.length >= 2) {
      const parsed = decodeFrame(this.#buffer);
      if (!parsed) return;
      this.#buffer = this.#buffer.subarray(parsed.size);
      this.#handle(parsed.opcode, parsed.payload);
    }
  }

  #handle(opcode: number, payload: Buffer): void {
    switch (opcode) {
      case 0x1:
        this.#handlers.onText(payload.toString('utf8'));
        return;
      case 0x8:
        this.close();
        return;
      case 0x9:
        this.#socket.write(encodeFrame(0xa, payload));
        return;
      case 0xa:
        return;
      default:
        this.close();
    }
  }

  #finish(): void {
    if (this.#closed) return;
    this.#closed = true;
    this.#handlers.onClose();
  }
}

const encodeFrame = (opcode: number, payload: Buffer): Buffer => {
  const length = payload.length;
  let header: Buffer;
  if (length < 126) {
    header = Buffer.alloc(2);
    header[1] = length;
  } else if (length < 65536) {
    header = Buffer.alloc(4);
    header[1] = 126;
    header.writeUInt16BE(length, 2);
  } else {
    header = Buffer.alloc(10);
    header[1] = 127;
    header.writeUInt32BE(0, 2);
    header.writeUInt32BE(length, 6);
  }
  header[0] = 0x80 | opcode;
  return Buffer.concat([header, payload]);
};

const decodeFrame = (
  buffer: Buffer,
): { opcode: number; payload: Buffer; size: number } | null => {
  const second = buffer[1]!;
  const masked = (second & 0x80) !== 0;
  let length = second & 0x7f;
  let offset = 2;
  if (length === 126) {
    if (buffer.length < 4) return null;
    length = buffer.readUInt16BE(2);
    offset = 4;
  } else if (length === 127) {
    if (buffer.length < 10) return null;
    length = buffer.readUInt32BE(6);
    offset = 10;
  }
  const maskSize = masked ? 4 : 0;
  const size = offset + maskSize + length;
  if (buffer.length < size) return null;
  let payload = buffer.subarray(offset + maskSize, size);
  if (masked) {
    const mask = buffer.subarray(offset, offset + 4);
    const copy = Buffer.alloc(payload.length);
    for (let i = 0; i < payload.length; i++) copy[i] = payload[i]! ^ mask[i % 4]!;
    payload = copy;
  }
  return { opcode: buffer[0]! & 0x0f, payload, size };
};
