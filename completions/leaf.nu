def "nu-complete leaf refs" [] {
  ^git for-each-ref --format='%(refname:short)' refs/heads refs/remotes refs/tags
  | complete
  | get stdout
  | lines
}

def "nu-complete leaf types" [] {
  [md rst html txt]
}

def "nu-complete leaf font" [] {
  [list select reset]
}

def "nu-complete leaf skills" [] {
  [leaf leaf-plan leaf-review leaf-config leaf-sim leaf-design leaf-extensions]
}

def "nu-complete leaf extensions" [scope: string] {
  try {
    ^leaf extension list $scope --json | complete | get stdout | from json
    | where id =~ '^[a-z0-9][-a-z0-9_.]*$'
  } catch { [] }
}

def "nu-complete leaf installed" [] {
  nu-complete leaf extensions '--installed' | get id
}

def "nu-complete leaf available" [] {
  nu-complete leaf extensions '--offline' | get id
}

def "nu-complete leaf install" [] {
  let ids = nu-complete leaf extensions '--offline' | where kind != builtin or status == available | get id
  {completions: $ids, fallback: true}
}

def "nu-complete leaf run" [] {
  nu-complete leaf extensions '--installed'
  | where installed and enabled and kind == community
  | get id
}

def "nu-complete leaf profiles" [] {
  [standard reader custom]
}

def "nu-complete leaf voices" [] {
  [
    en-US-EmmaMultilingualNeural en-US-AriaNeural en-US-GuyNeural
    en-GB-SoniaNeural en-GB-RyanNeural en-AU-NatashaNeural en-IN-NeerjaNeural
  ]
}

module leaf-root {
  def "nu-complete leaf commands" [] {
    let commands = try {
      ^leaf extension list --installed --json | complete | get stdout | from json
      | where installed and enabled and kind == community
      | get id
    } catch { [] }
    {completions: $commands, fallback: true}
  }

  export extern "leaf" [
    target?: path@"nu-complete leaf commands"
    ...args: string
    --help(-h)
  ]
}
export use leaf-root *

def "nu-complete leaf open" [] {
  {completions: [extensions], fallback: true}
}

export extern "leaf open" [
  --browser
  --reader
  --database-url
  --model
  --type: string@"nu-complete leaf types"
  --heading: string
  ...documents: path@"nu-complete leaf open"
]

export extern "leaf docs" [
  --here
  project: string
  ...topic: string
]

export extern "leaf play" [
  ...song: path
]

export extern "leaf diff" [
  --staged(-s)
  --branch(-b)
  --inline(-i)
  --base: string@"nu-complete leaf refs"
  --range(-r): string
  --patch: path
  ...targets: path
]

export extern "leaf pr" [
  ...targets: string
]

export extern "leaf plan" [
  --wait
  --print
  --reply-to: string
  --result: path
  --title: string
  plan?: path
]

export extern "leaf review" [
  --wait
  --print
  --reply-to: string
  --result: path
  --staged(-s)
  --branch(-b)
  --inline(-i)
  --base: string@"nu-complete leaf refs"
  --range(-r): string
  --patch: path
  ...targets: path
]

export extern "leaf agent" []

export extern "leaf agent setup" [
  --yes(-y)
  --dry-run(-n)
]

export extern "leaf agent skill" [
  name?: string@"nu-complete leaf skills"
]

export extern "leaf extension" []

export extern "leaf extension manage" []

export extern "leaf extension cleanup" []

export extern "leaf extension list" [
  --installed
  --json
  --offline
  --repair
]

export extern "leaf extension info" [
  id: string@"nu-complete leaf available"
  --offline
]

export extern "leaf extension install" [
  source: directory@"nu-complete leaf install"
  --yes
]

export extern "leaf extension run" [
  id?: string@"nu-complete leaf run"
  ...args: string
]

export extern "leaf extension disable" [
  id: string@"nu-complete leaf installed"
]

export extern "leaf extension enable" [
  id: string@"nu-complete leaf installed"
]

export extern "leaf extension remove" [
  id: string@"nu-complete leaf installed"
]

export extern "leaf extension update" [
  id: string@"nu-complete leaf installed"
  --yes
]

export extern "leaf extension rollback" [
  id: string@"nu-complete leaf installed"
]

export extern "leaf extension profile" [
  profile?: string@"nu-complete leaf profiles"
]

export extern "leaf extension check" [
  directory: directory
]

export extern "leaf config" []

export extern "leaf config path" []

export extern "leaf config check" []

export extern "leaf config keys" []

export extern "leaf config translate" []

export extern "leaf browser" [
  --webkit
  --overlay
  address?: string
]

export extern "leaf browser bar" []

export extern "leaf browser setup" []

export extern "leaf board" [
  --export: path
  board?: path
]

export extern "leaf whiteboard" [
  --export: path
  board?: path
]

export extern "leaf comments" [
  --json
]

export extern "leaf ask" [
  --title: string
  --question: string
]

export extern "leaf rex" []

export extern "leaf rex install" []

export extern "leaf rex uninstall" []

export extern "leaf voice" [
  voice?: string@"nu-complete leaf voices"
]

export extern "leaf voices" []

export extern "leaf font" [
  --pick
  action?: string@"nu-complete leaf font"
  font?: string
]

export extern "leaf agents" []

export extern "leaf version" []

export extern "leaf upgrade" [
  --check
]

export extern "leaf update" [
  --check
]

export extern "leaf sponsor" []

export extern "leaf sponsors" []
