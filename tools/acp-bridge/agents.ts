export type AgentId = 'grok' | 'claude' | 'agy';

export type AgentCommand = {
  command: string;
  args: readonly string[];
  envKeys: readonly string[];
  readOnlyMode: string | null;
  modeNote: string;
};

export const AGENT_COMMANDS: Record<AgentId, AgentCommand> = {
  grok: {
    command: 'grok',
    args: ['agent', 'stdio'],
    envKeys: ['XAI_API_KEY'],
    readOnlyMode: null,
    modeNote: 'grok has no client-toggleable ACP read-only or plan mode. The bridge does not pass --always-approve. Write and execute permission kinds are still auto-rejected.',
  },
  claude: {
    command: 'claude-agent-acp',
    args: [],
    envKeys: ['ANTHROPIC_API_KEY', 'CLAUDE_CODE_EXECUTABLE'],
    readOnlyMode: 'plan',
    modeNote: 'After session/new the bridge sets Claude mode to plan. Page requests to leave plan are refused.',
  },
  agy: {
    command: 'agy',
    args: ['acp', '--sandbox'],
    envKeys: [],
    readOnlyMode: 'plan',
    modeNote: 'agy starts with --sandbox. After session/new the bridge sets mode to plan. Plan mode is not a hard write wall on every agy build; permission auto-reject remains the enforcement.',
  },
};

export const isAgentId = (value: string): value is AgentId =>
  value === 'grok' || value === 'claude' || value === 'agy';
