Feature Request: ASD-STE100 Document Conversion

Objective
Add a feature that rewrites Markdown documents in ASD-STE100 (Simplified Technical English).

1. Settings and API Keys

Add a Settings button to the application.

When the user clicks the Settings button, open a configuration window.

In this window, let the user enter and safely store API keys for four providers: OpenRouter, Claude, OpenAI, and Gemini.

The user can store keys for one provider or for all four providers.

2. Model Selection

For each stored API key, let the user select one model.

For OpenRouter, provide a picker that filters by model family and then by model name.

For Claude, OpenAI, and Gemini, provide a standard model picker.

Save the API keys and model selections when the user clicks Save.

3. Document Conversion

Check two conditions: the user has saved at least one API key, and the current document is saved on disk.

When both conditions are true, enable a new button: Create ASD-STE100 Version.

When the user clicks this button, send the document text to the selected model.

Include a system prompt that instructs the model to rewrite the text in ASD-STE100.

4. Display and File Saving

Show the rewritten text in a split window on the right side of the editor.

Support this split window in both Edit mode and View mode.

Provide a Save button for the rewritten text.

Set the default file name to [original-filename]-STE.md.

Review
Give your assessment of this design. Identify any technical risks before you write code.