# Krtek's desktop app for Linux

A Qt Quick app and a client of the service's gRPC interface, like the `krtek` command. It needs
Qt 6.8 or later, a C++20 compiler and CMake 3.28.

## Build and test

Install the packages, in this folder:

```sh
sudo pacman -S --needed $(cat scripts/packages/arch)      # Arch
sudo apt install $(cat scripts/packages/debian)           # Debian 13
sudo dnf install $(cat scripts/packages/fedora)           # Fedora
```

Then:

```sh
scripts/build-dev                  # builds into build-dev
build-dev/app/krtek-gui            # starts the app
scripts/run-ci-local               # everything a commit has to pass
scripts/run-tests [pattern]        # all tests, or some
scripts/run-sanitizers address     # all tests with AddressSanitizer and UBSan
```

The scripts run only in a virtual machine or a container. `KRTEK_QT_ALLOW_HOST=1` switches that off.

The code that Qt generates from the protos is the slow part: one file takes a minute or two and
up to 2.6 GB. The scripts use ccache if it is installed, and then it is compiled only when the protos
change.

## Install and package

`cmake --install <build folder>` installs the program, the desktop file and the icons.
[docs/linux-packages.md](../../docs/linux-packages.md) tells how to make packages. They are built as Release
and without ccache.

What the app needs while it runs, but doesn't link, is listed in `dist-assets/linux/qt/`: the QML modules, the
plugins for pictures and for Wayland, and programs such as `ping`. Add a new one there too, or the app opens here
and not for users. The workflow `linux-packages.yml` notices that.

## Parts

| Folder | Library | What it is |
|---|---|---|
| `core/` | `krtek-core` | All decisions and texts. Only QtCore |
| `service/` | `krtek-service` | The gRPC client. The only code that sees the generated types |
| `ui/` | `Krtek.Ui` | Theme and controls. Knows neither the app nor the service |
| `app/` | `Krtek.App` | The window, its pages, and the classes behind them. `main.cpp` is the program |

QML only shows state and forwards what the user does. Files are found by folder, so a new one needs
no change in CMake.

## Controls

`Krtek.Ui` has the theme and all controls. A control shows the value it is given and asks for another one
with a signal. It knows neither the page nor the app. The sizes and colors are those of the Electron app.

The gallery shows them in all their states:

```sh
build-dev/tests/krtek-gallery --list
build-dev/tests/krtek-gallery --page Rows
build-dev/tests/krtek-gallery --page Fields --size 820x900 --language pl --save fields.png
```

A page is a file `tests/ui/gallery/<Name>Page.qml`.

## Adding a page

`Session` in `app/` owns everything behind the window: the client, the state of the service, settings,
navigation, and the parts that act on them (`Connection`, `WireGuard`, `Account` ...). A page is four things:

1. **What it shows**, in `core/`: a struct with a property for everything on the page, and a function that
   makes it from the state and the `Catalog`. All decisions and texts are here. See `core/home/main-page.h`.
2. **A controller** in `app/`, `MainController`: gets the `Session`, calls that function when something has
   changed and emits `changed()`. It has one `Q_INVOKABLE` for each thing the user can do, which it hands on.
   A list is a `RowsOf<Row>` of `core/row-list.h`: its rows stay the same while others come and go, and a
   delegate gets the properties of `Row`. If it can be long, as that of the servers, it is shown in a
   `LongList`, which only makes the rows that are seen. A page with Cancel and Save is an
   `EditorController`, which asks before changes are lost.
3. **The file** in `app/`, `MainPage.qml`: a `PageFrame` with `required property MainController controller`.
   It binds to `controller.state` and calls the controller. It asks nothing else, and nobody reaches into it.
4. **A line in `pageKind()`** in `app/page-kinds.cpp`, which connects the route with both.

Routes are in `core/navigation-rules.h`. A page opens with `session.navigation.push(Route::Main)`. The window
slides it in, gives the focus to its title and brings the user back to where they had scrolled.

A page with Cancel and Save is an `EditorPage.qml`. A page that shows a step inside of itself, such as the
review of an import, calls `setInnerStep()` of `EditorController`: Back then leaves the step, and not the page.
Keys that the user types are only in their fields (`keepsText` and `FormText`), never in a property.

What a page reads to screen readers while it is open, it puts into `announcement`. Buttons at the bottom of a
page are in a column that is at least `bodyHeight` high, or in the `footer` if the rest scrolls.

Tests: the function in `tests/core/`, and the page in `tests/window/` with `AppForTests`. That opens the
real window on a scene of the fake service and finds controls by their accessible names:

```cpp
AppForTests app(u"tunnel-saved"_s);
app.click(u"WireGuard"_s, QAccessible::CheckBox);
QTRY_COMPARE(app.description(u"WireGuard"_s), u"Connected"_s);
```

`NetworkApp` adds what the longer pages need: it scrolls to what it clicks, finds one of several controls with the
same name, reads dialogs, and measures whether anything has moved.

Classes behind a page can be tested without a window, with `SessionForTests`. `AppsForTests` makes a computer
with other apps, and stand-ins for the programs that Krtek starts.

Pictures: a line in `tests/pictures/main.cpp`, or with more steps as in `account-pictures.cpp`. This takes all of them, in both sizes, or those that start with
a name. It needs a session bus of its own, because it stands in for the file portal:

```sh
dbus-run-session --config-file=tests/session-bus.conf -- build-dev/tests/krtek-pictures <folder> --only main
```

Next to each picture is a file with the place, font and color of every text, control and icon in it, so that
programs can compare pictures too.

## Texts

The texts and translations are those of `desktop/packages/mullvad-vpn/locales`. C++ writes
`catalog.text(translatable("home-view", "Connected"))`, QML `Tr.now.text("home-view", "Connected")`,
each with the context and the text of `messages.pot`. `check-texts.py` fails for any other text. New
wording goes into `tests/new-texts.txt` until it is approved.

Texts that the shared files have no translation for have one in `locales/<language>/krtek.po`. The app
looks there first, then in the shared files, and shows English for a text that neither has. Write a new
text into the files of all languages, or `check-texts.py` fails. `check-translations.py` compares them with
the English text: placeholders, names, plural forms, quotation marks. Words that are the same in both go
into `tests/same-as-english.txt`. `tst_translated-pages.cpp` opens every page in every language in the
smallest window and fails for a text that is cut. "What's new" is only in English.

## Tests

`tests/<part>/tst_<name>.cpp` (Qt Test) or `.qml` (Qt Quick Test, in `ui/`) becomes the test
`<part>-<name>`. `tests/test-env` gives each a home, a runtime folder and a session bus of its own, and
lets it fail for any warning from QML.

`tests/fake-service` stands in for the service, with named scenes. See its README.
`tests/real-service/check-real-service.sh` tries the client on the installed service, in a virtual
machine that is only for tests.

`check-qml-is-ui-only.py` finds logic in QML. `check-unused-functions.py` finds functions of `core/`
and `service/` that the program doesn't use. Exceptions are in `unused-functions.allowlist`, each with
its reason.
