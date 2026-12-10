#include <stdio.h>
#include <stdlib.h>
#include <string>
#include <sys/stat.h>
#include <unistd.h>

static const char fake_flatpak_spawn_script[] =
    "#!/bin/sh\n"
    "for a in \"$@\"; do printf '%s\\n' \"$a\" >> \"$FAKE_FLATPAK_LOG\"; done\n"
    "printf -- '--end--\\n' >> \"$FAKE_FLATPAK_LOG\"\n"
    "[ \"$1\" = --host ] || { echo 'fake flatpak-spawn: no --host' >&2; exit 90; }\n"
    "shift\n"
    "while [ $# -gt 0 ]; do\n"
    "    case $1 in\n"
    "        --watch-bus) ;;\n"
    "        --directory=*) cd \"${1#--directory=}\" || exit 91 ;;\n"
    "        --env=*) export \"${1#--env=}\" ;;\n"
    "        --unset-env=*) unset \"${1#--unset-env=}\" ;;\n"
    "        -*) echo \"fake flatpak-spawn: unknown option $1\" >&2; exit 92 ;;\n"
    "        *) break ;;\n"
    "    esac\n"
    "    shift\n"
    "done\n"
    "exec \"$@\"\n";

static bool
fake_flatpak_spawn_install(const std::string &dir, const std::string &log){
    std::string path = dir + "/flatpak-spawn";
    FILE *file = fopen(path.c_str(), "wb");
    if (file == 0){
        return(false);
    }
    fputs(fake_flatpak_spawn_script, file);
    fclose(file);
    if (chmod(path.c_str(), 0755) != 0){
        return(false);
    }
    const char *old_path = getenv("PATH");
    std::string new_path = dir + ":" + ((old_path != 0) ? old_path : "/usr/bin:/bin");
    setenv("PATH", new_path.c_str(), 1);
    setenv("FAKE_FLATPAK_LOG", log.c_str(), 1);
    setenv("FIVEED_HOST_COMMANDS", "1", 1);
    return(true);
}

static void
fake_flatpak_spawn_remove(void){
    unsetenv("FIVEED_HOST_COMMANDS");
}
