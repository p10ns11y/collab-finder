export type AgentId = 'grok' | 'claude' | 'agy';

export type AgentCommand = {
  command: string;
  args: readonly string[];
};

export const AGENT_COMMANDS: Record<AgentId, AgentCommand> = {
  grok: { command: 'grok', args: ['agent', 'stdio'] },
  claude: { command: 'claude-agent-acp', args: [] },
  agy: { command: 'agy', args: ['acp'] },
};

export const isAgentId = (value: string): value is AgentId =>
  value === 'grok' || value === 'claude' || value === 'agy';
