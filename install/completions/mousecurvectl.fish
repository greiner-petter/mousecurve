# Print an optspec for argparse to handle cmd's options that are independent of any subcommand.
function __fish_mousecurvectl_global_optspecs
    string join \n h/help V/version
end

function __fish_mousecurvectl_needs_command
    # Figure out if the current invocation already has a command.
    set -l cmd (commandline -opc)
    set -e cmd[1]
    argparse -s (__fish_mousecurvectl_global_optspecs) -- $cmd 2>/dev/null
    or return
    if set -q argv[1]
        # Also print the command, so this can be used to figure out what it is.
        echo $argv[1]
        return 1
    end
    return 0
end

function __fish_mousecurvectl_using_subcommand
    set -l cmd (__fish_mousecurvectl_needs_command)
    test -z "$cmd"
    and return 1
    contains -- $cmd[1] $argv
end

complete -c mousecurvectl -n "__fish_mousecurvectl_needs_command" -s h -l help -d 'Print help'
complete -c mousecurvectl -n "__fish_mousecurvectl_needs_command" -s V -l version -d 'Print version'
complete -c mousecurvectl -n "__fish_mousecurvectl_needs_command" -f -a "status" -d 'Show which mice have the curve'
complete -c mousecurvectl -n "__fish_mousecurvectl_needs_command" -f -a "watch" -d 'Print a line whenever the state changes, for status bars'
complete -c mousecurvectl -n "__fish_mousecurvectl_needs_command" -f -a "apply" -d 'Apply the settings file to every mouse; runs at login'
complete -c mousecurvectl -n "__fish_mousecurvectl_needs_command" -f -a "on" -d 'Turn acceleration on'
complete -c mousecurvectl -n "__fish_mousecurvectl_needs_command" -f -a "off" -d 'Turn acceleration off; mice keep moving, without the curve'
complete -c mousecurvectl -n "__fish_mousecurvectl_needs_command" -f -a "toggle" -d 'Turn acceleration on if it is off, and off if it is on'
complete -c mousecurvectl -n "__fish_mousecurvectl_needs_command" -f -a "profile" -d 'List the profiles, or switch every mouse to one'
complete -c mousecurvectl -n "__fish_mousecurvectl_needs_command" -f -a "speed" -d 'Print the speed of accelerated mice in counts per millisecond while they move'
complete -c mousecurvectl -n "__fish_mousecurvectl_needs_command" -f -a "check" -d 'Check a settings file, by default the one in use'
complete -c mousecurvectl -n "__fish_mousecurvectl_needs_command" -f -a "import-rawaccel" -d 'Add the profiles from a Raw Accel settings.json and use the first'
complete -c mousecurvectl -n "__fish_mousecurvectl_needs_command" -f -a "import-yeetmouse" -d 'Add the curve from a YeetMouse yeetmouse.conf as a profile and use it'
complete -c mousecurvectl -n "__fish_mousecurvectl_needs_command" -f -a "completions" -d 'Print the completion script for a shell'
complete -c mousecurvectl -n "__fish_mousecurvectl_needs_command" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand status" -l json -d 'Print the status as JSON'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand status" -s h -l help -d 'Print help'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand watch" -l format -r -f -a "text\t''
json\t''
waybar\t''"
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand watch" -s h -l help -d 'Print help'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand apply" -l notify -d 'Also send a notification about whatever changed'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand apply" -s h -l help -d 'Print help'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand on" -s h -l help -d 'Print help'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand off" -s h -l help -d 'Print help'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand toggle" -s h -l help -d 'Print help'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand profile" -s h -l help -d 'Print help'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand speed" -s h -l help -d 'Print help'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand check" -s h -l help -d 'Print help'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand import-rawaccel" -s h -l help -d 'Print help'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand import-yeetmouse" -s h -l help -d 'Print help'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand completions" -s h -l help -d 'Print help'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand help; and not __fish_seen_subcommand_from status watch apply on off toggle profile speed check import-rawaccel import-yeetmouse completions help" -f -a "status" -d 'Show which mice have the curve'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand help; and not __fish_seen_subcommand_from status watch apply on off toggle profile speed check import-rawaccel import-yeetmouse completions help" -f -a "watch" -d 'Print a line whenever the state changes, for status bars'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand help; and not __fish_seen_subcommand_from status watch apply on off toggle profile speed check import-rawaccel import-yeetmouse completions help" -f -a "apply" -d 'Apply the settings file to every mouse; runs at login'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand help; and not __fish_seen_subcommand_from status watch apply on off toggle profile speed check import-rawaccel import-yeetmouse completions help" -f -a "on" -d 'Turn acceleration on'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand help; and not __fish_seen_subcommand_from status watch apply on off toggle profile speed check import-rawaccel import-yeetmouse completions help" -f -a "off" -d 'Turn acceleration off; mice keep moving, without the curve'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand help; and not __fish_seen_subcommand_from status watch apply on off toggle profile speed check import-rawaccel import-yeetmouse completions help" -f -a "toggle" -d 'Turn acceleration on if it is off, and off if it is on'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand help; and not __fish_seen_subcommand_from status watch apply on off toggle profile speed check import-rawaccel import-yeetmouse completions help" -f -a "profile" -d 'List the profiles, or switch every mouse to one'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand help; and not __fish_seen_subcommand_from status watch apply on off toggle profile speed check import-rawaccel import-yeetmouse completions help" -f -a "speed" -d 'Print the speed of accelerated mice in counts per millisecond while they move'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand help; and not __fish_seen_subcommand_from status watch apply on off toggle profile speed check import-rawaccel import-yeetmouse completions help" -f -a "check" -d 'Check a settings file, by default the one in use'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand help; and not __fish_seen_subcommand_from status watch apply on off toggle profile speed check import-rawaccel import-yeetmouse completions help" -f -a "import-rawaccel" -d 'Add the profiles from a Raw Accel settings.json and use the first'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand help; and not __fish_seen_subcommand_from status watch apply on off toggle profile speed check import-rawaccel import-yeetmouse completions help" -f -a "import-yeetmouse" -d 'Add the curve from a YeetMouse yeetmouse.conf as a profile and use it'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand help; and not __fish_seen_subcommand_from status watch apply on off toggle profile speed check import-rawaccel import-yeetmouse completions help" -f -a "completions" -d 'Print the completion script for a shell'
complete -c mousecurvectl -n "__fish_mousecurvectl_using_subcommand help; and not __fish_seen_subcommand_from status watch apply on off toggle profile speed check import-rawaccel import-yeetmouse completions help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
