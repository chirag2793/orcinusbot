import * as React from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { FormattedMessage, useIntl } from "react-intl";
import { Button, ConfirmDialog, Input, Textarea } from "../../components/ui";
import { DEFAULT_MODEL, getBotModel, useWorkspace } from "./workspace";

function BotForm({ mode }: { readonly mode: "create" | "configure" }): React.ReactElement {
  const intl = useIntl();
  const { selectedBot, createBot, updateBot, setDialog, errorMessage } = useWorkspace();
  const editing = mode === "configure" ? selectedBot : null;
  const [name, setName] = React.useState(editing?.name ?? "");
  const [model, setModel] = React.useState(editing ? getBotModel(editing) : "");
  const rawPrompt = editing?.config["system_prompt"];
  const [prompt, setPrompt] = React.useState(typeof rawPrompt === "string" ? rawPrompt : "");
  const [busy, setBusy] = React.useState(false);

  const submit = async (event: React.SyntheticEvent): Promise<void> => {
    event.preventDefault();
    if (!name.trim()) {
      return;
    }
    setBusy(true);
    const save = editing ? updateBot : createBot;
    await save(name.trim(), model.trim(), prompt.trim());
    setBusy(false);
  };

  return (
    <form className="stack" onSubmit={(e) => void submit(e)}>
      {errorMessage ? <p role="alert">{errorMessage}</p> : null}
      <Input
        label={intl.formatMessage(
          editing
            ? { id: "bots.editNameLabel", defaultMessage: "Edit bot name" }
            : { id: "bots.nameLabel", defaultMessage: "Bot name" },
        )}
        value={name}
        onChange={(e) => {
          setName(e.target.value);
        }}
        required
      />
      <Input
        label={intl.formatMessage(
          editing
            ? { id: "bots.editModelLabel", defaultMessage: "Edit primary model" }
            : { id: "bots.modelLabel", defaultMessage: "Primary model" },
        )}
        value={model}
        placeholder={DEFAULT_MODEL}
        onChange={(e) => {
          setModel(e.target.value);
        }}
      />
      <Textarea
        label={intl.formatMessage(
          editing
            ? { id: "bots.editSystemPromptLabel", defaultMessage: "Edit system instructions" }
            : { id: "bots.systemPromptLabel", defaultMessage: "System instructions" },
        )}
        value={prompt}
        onChange={(e) => {
          setPrompt(e.target.value);
        }}
      />
      <div className="cluster" style={{ justifyContent: "space-between" }}>
        {editing ? (
          <Button
            variant="danger"
            onClick={() => {
              setDialog("delete");
            }}
          >
            <FormattedMessage id="bots.delete" defaultMessage="Delete bot" />
          </Button>
        ) : (
          <span />
        )}
        <div className="cluster">
          <Button
            variant="ghost"
            onClick={() => {
              setDialog(null);
            }}
          >
            <FormattedMessage id="common.cancel" defaultMessage="Cancel" />
          </Button>
          <Button type="submit" variant="primary" disabled={busy}>
            {editing ? (
              <FormattedMessage id="bots.updateBot" defaultMessage="Update bot" />
            ) : (
              <FormattedMessage id="bots.saveBot" defaultMessage="Save bot" />
            )}
          </Button>
        </div>
      </div>
    </form>
  );
}

export function BotDialogs(): React.ReactElement {
  const intl = useIntl();
  const { dialog, setDialog, selectedBot, deleteBot } = useWorkspace();
  const formMode = dialog === "create" || dialog === "configure" ? dialog : null;

  return (
    <>
      <Dialog.Root
        open={formMode !== null}
        onOpenChange={(open) => {
          if (!open) {
            setDialog(null);
          }
        }}
      >
        <Dialog.Portal>
          <Dialog.Overlay className="ui-dialog-overlay" />
          <Dialog.Content className="ui-dialog-content" aria-describedby={undefined}>
            <Dialog.Title className="ui-dialog-title">
              {formMode === "configure" ? (
                <FormattedMessage id="bots.configure" defaultMessage="Configure bot" />
              ) : (
                <FormattedMessage id="bots.create" defaultMessage="Create bot" />
              )}
            </Dialog.Title>
            {formMode ? <BotForm mode={formMode} /> : null}
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>

      <ConfirmDialog
        open={dialog === "delete"}
        onOpenChange={(open) => {
          if (!open) {
            setDialog(null);
          }
        }}
        title={intl.formatMessage({ id: "bots.deleteConfirmTitle", defaultMessage: "Delete bot" })}
        description={intl.formatMessage(
          {
            id: "bots.deleteConfirmDescription",
            defaultMessage:
              "Are you sure you want to delete or archive {name}? This action will be recorded in the audit log.",
          },
          { name: selectedBot?.name ?? "" },
        )}
        confirmVariant="danger"
        onConfirm={deleteBot}
      />
    </>
  );
}
