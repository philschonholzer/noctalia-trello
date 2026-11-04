self:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.programs.trello-tray;
  tomlFormat = pkgs.formats.toml { };
  exe = lib.getExe cfg.package;

  settings = lib.filterAttrs (_: v: v != null) cfg.settings;
in
{
  options.programs.trello-tray = {
    enable = lib.mkEnableOption "trello-tray, a status bar app showing your in-progress Trello cards";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      defaultText = lib.literalExpression "trello-tray.packages.\${pkgs.stdenv.hostPlatform.system}.default";
      description = "The trello-tray package to use.";
    };

    settings = lib.mkOption {
      type = lib.types.submodule {
        freeformType = tomlFormat.type;
        options = {
          refresh_interval = lib.mkOption {
            type = lib.types.ints.between 60 3600;
            default = 300;
            description = "Seconds between refreshes. Opening the popup always refreshes.";
          };

          open_command = lib.mkOption {
            type = lib.types.nullOr lib.types.str;
            default = null;
            example = "firefox --new-window";
            description = ''
              Command used to open a card; the URL is appended as the last argument.
              Defaults to `webapp-trello` if installed, else `xdg-open` (Linux) or `open` (macOS).
            '';
          };

          boards = lib.mkOption {
            type = lib.types.listOf (
              lib.types.submodule {
                options = {
                  board = lib.mkOption {
                    type = lib.types.str;
                    description = "Board name (case-sensitive).";
                  };
                  list = lib.mkOption {
                    type = lib.types.str;
                    description = ''
                      List name (case-sensitive). Leading emoji are ignored, so
                      "In Arbeit" matches "⚙️ In Arbeit".
                    '';
                  };
                };
              }
            );
            default = [ ];
            example = [
              {
                board = "Work Projects";
                list = "In Progress";
              }
            ];
            description = "Cards assigned to you in these lists are shown, in this order.";
          };
        };
      };
      default = { };
      example = lib.literalExpression ''
        {
          refresh_interval = 600;
          boards = [
            { board = "Work Projects"; list = "In Progress"; }
          ];
        }
      '';
      description = ''
        Contents of `config.toml`. See `config.example.toml` in the repository.

        Anything put in `auth` ends up in the world-readable Nix store.
        Prefer {option}`environmentFile` for the API key and token.
      '';
    };

    environmentFile = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "/run/agenix/trello-tray";
      description = ''
        Path to a file with `TRELLO_API_KEY=...` and `TRELLO_TOKEN=...` lines,
        read at service start. Keeps the credentials out of the Nix store.
        Get them at <https://trello.com/app-key>.
      '';
    };

    autostart = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = ''
        Start trello-tray with the graphical session (systemd user service on
        Linux, LaunchAgent on macOS).
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = [
      {
        assertion = settings.boards != [ ];
        message = "programs.trello-tray.settings.boards needs at least one entry.";
      }
      {
        assertion = cfg.environmentFile != null || (settings.auth.api_key or "") != "";
        message = "programs.trello-tray needs credentials: set environmentFile or settings.auth.";
      }
    ];

    home.packages = [ cfg.package ];

    xdg.configFile."trello-tray/config.toml".source = tomlFormat.generate "trello-tray-config.toml" settings;

    systemd.user.services.trello-tray = lib.mkIf (cfg.autostart && pkgs.stdenv.hostPlatform.isLinux) {
      Unit = {
        Description = "Trello tasks status bar app";
        PartOf = [ "graphical-session.target" ];
        After = [ "graphical-session.target" ];
      };
      Service = {
        ExecStart = exe;
        Restart = "on-failure";
        RestartSec = 5;
      }
      // lib.optionalAttrs (cfg.environmentFile != null) {
        EnvironmentFile = cfg.environmentFile;
      };
      Install.WantedBy = [ "graphical-session.target" ];
    };

    launchd.agents.trello-tray = lib.mkIf (cfg.autostart && pkgs.stdenv.hostPlatform.isDarwin) {
      enable = true;
      config = {
        ProgramArguments =
          if cfg.environmentFile == null then
            [ exe ]
          else
            [
              "/bin/sh"
              "-c"
              ''set -a; . "$1"; exec "$2"''
              "trello-tray"
              cfg.environmentFile
              exe
            ];
        RunAtLoad = true;
        KeepAlive.SuccessfulExit = false;
        ProcessType = "Interactive";
      };
    };
  };
}
