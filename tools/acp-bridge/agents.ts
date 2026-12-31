export type AgentId = 'kanithanj' | 'grok' | 'claude' | 'agy';

export type AgentCommand = {
  command: string;
  args: readonly string[];
  envKeys: readonly string[];
  readOnlyMode: string | null;
  slashPrompts: boolean;
  codingAgent: boolean;
  modeNote: string;
};

export const DEFAULT_AGENT: AgentId = 'kanithanj';

export const CODING_AGENT_WARNING =
  'coding agents can auto-approve from global config and bypass the bridge permission checks';

export const AGENT_COMMANDS: Record<AgentId, AgentCommand> = {
  kanithanj: {
    command: 'kanithanj-acp',
    args: [],
    envKeys: ['KANITHANJ_STATE_DB'],
    readOnlyMode: null,
    slashPrompts: true,
    codingAgent: false,
    modeNote: 'kanithanj-acp has no shell or file tools. It is deny by default, every approval goes through session/request_permission, and a missing answer is a refusal. Nothing submits.',
  },
  grok: {
    command: 'grok',
    args: ['agent', 'stdio'],
    envKeys: ['XAI_API_KEY'],
    readOnlyMode: null,
    slashPrompts: false,
    codingAgent: true,
    modeNote: 'grok has no client-toggleable ACP read-only or plan mode. The bridge does not pass --always-approve. Write and execute permission kinds are still auto-rejected.',
  },
  claude: {
    command: 'claude-agent-acp',
    args: [],
    envKeys: ['ANTHROPIC_API_KEY', 'CLAUDE_CODE_EXECUTABLE'],
    readOnlyMode: 'plan',
    slashPrompts: false,
    codingAgent: true,
    modeNote: 'After session/new the bridge sets Claude mode to plan. Page requests to leave plan are refused.',
  },
  agy: {
    command: 'agy',
    args: ['acp', '--sandbox'],
    envKeys: [],
    readOnlyMode: 'plan',
    slashPrompts: false,
    codingAgent: true,
    modeNote: 'agy starts with --sandbox. After session/new the bridge sets mode to plan. Plan mode is not a hard write wall on every agy build; permission auto-reject remains the enforcement.',
  },
};

export const isAgentId = (value: string): value is AgentId =>
  value === 'kanithanj' || value === 'grok' || value === 'claude' || value === 'agy';

export const spawnArgs = (agent: AgentId, db: string | undefined): string[] => {
  const spec = AGENT_COMMANDS[agent];
  if (agent !== 'kanithanj') return [...spec.args];
  return db ? ['--db', db] : [];
};
