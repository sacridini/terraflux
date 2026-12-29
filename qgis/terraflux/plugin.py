# SPDX-License-Identifier: GPL-3.0-or-later
"""The plugin: loads the Processing provider that comes with the Terraflux installed on this computer."""

import html
import importlib
import sys

from qgis.core import Qgis, QgsApplication, QgsMessageLog, QgsSettings
from qgis.PyQt.QtCore import Qt, QUrl
from qgis.PyQt.QtGui import QCursor, QDesktopServices
from qgis.PyQt.QtWidgets import QAction, QMessageBox, QPushButton

from . import locate
from .words import tr

DOWNLOAD = "https://github.com/sacridini/terraflux/releases/latest"
PROGRAM = "terraflux/program"    # the setting that names another terraflux
MENU = "Terraflux"


class TerrafluxPlugin:
    def __init__(self, iface):
        self.iface = iface
        self.provider = None
        self.action = None
        self._folder = None

    def initGui(self):
        self.action = QAction(tr("Check and repair..."), self.iface.mainWindow())
        self.action.triggered.connect(self.repair)
        self.iface.addPluginToMenu(MENU, self.action)
        self.initProcessing()

    def initProcessing(self):
        """Also what qgis_process calls, without a window."""
        found = self._found()
        if found is None:
            self._say(tr("Terraflux is not installed on this computer: its tools need it."), tr("Download"),
                      self._download)
            return
        if found.tools is None:
            self._say(tr("{program} has no QGIS tools: update Terraflux.", program=found.program), tr("Download"),
                      self._download)
            return
        # (nothing written beside the tools: the folder is the program's, on macOS a signed application)
        kept, sys.dont_write_bytecode = sys.dont_write_bytecode, True
        try:
            self._folder = str(found.tools)
            sys.path.insert(0, self._folder)
            package = importlib.import_module(locate.PACKAGE)
            self.provider = package.provider(str(found.program))
        except Exception as e:  # noqa: BLE001 (a broken installation must not stop QGIS)
            self._forget()
            self._say(tr("The tools of {program} were not loaded: {why}", program=found.program, why=e), tr("Repair"),
                      self.repair)
            return
        finally:
            sys.dont_write_bytecode = kept
        QgsApplication.processingRegistry().addProvider(self.provider)

    def unload(self):
        if self.action is not None:
            self.iface.removePluginMenu(MENU, self.action)
            self.action = None
        self._remove()

    def _remove(self):
        if self.provider is not None:
            QgsApplication.processingRegistry().removeProvider(self.provider)
            self.provider = None
        self._forget()

    def _forget(self):
        """The tools are read again the next time: those of a Terraflux updated meanwhile."""
        if self._folder in sys.path:
            sys.path.remove(self._folder)
        for name in [n for n in sys.modules if n.split(".")[0] == locate.PACKAGE]:
            del sys.modules[name]

    @staticmethod
    def _found():
        return locate.find(QgsSettings().value(PROGRAM, "", type=str))

    # -- the repair -------------------------------------------------------------------------------------------------

    def checks(self):
        """What Terraflux's own check and repair says (`terraflux qgis repair`), and the tools loaded again. Rows of
        (what, state: good, note or wrong, why). None without a Terraflux."""
        found = self._found()
        if found is None:
            return None
        try:
            rows = [(c["what"], c["state"], c["why"]) for c in locate.repair(found.program)]
        except (OSError, ValueError) as e:
            rows = [("Terraflux", "wrong", tr("{program} did not check itself: {why} Update Terraflux.", program=found.program,
                                          why=e))]
        self._remove()
        self.initProcessing()
        n = len(self.provider.algorithms()) if self.provider else 0
        rows.append((tr("Processing toolbox"), "good", tr("{n} Terraflux tools are loaded.", n=n)) if n else
                    (tr("Processing toolbox"), "wrong", tr("Terraflux's tools were not loaded.")))
        return rows

    def repair(self):
        QgsApplication.setOverrideCursor(QCursor(Qt.CursorShape.WaitCursor))
        try:
            rows = self.checks()
        finally:
            QgsApplication.restoreOverrideCursor()
        box = QMessageBox(self.iface.mainWindow())
        box.setWindowTitle("Terraflux")
        if rows is None:
            box.setIcon(QMessageBox.Icon.Warning)
            box.setText(tr("Terraflux is not installed on this computer: its tools need it."))
            get = box.addButton(tr("Download"), QMessageBox.ButtonRole.AcceptRole)
            get.clicked.connect(self._download)
        else:
            wrong = any(state == "wrong" for _, state, _ in rows)
            box.setIcon(QMessageBox.Icon.Warning if wrong else QMessageBox.Icon.Information)
            box.setText(tr("Something is left to put right.") if wrong else tr("All is well with Terraflux in QGIS."))
            mark = {"good": "\u2713", "note": "\u2022", "wrong": "\u2717"}
            box.setInformativeText("".join(f"<p>{mark.get(state, '')} <b>{html.escape(what)}</b><br>{html.escape(why)}</p>"
                                           for what, state, why in rows))
        box.addButton(QMessageBox.StandardButton.Close)
        box.exec()

    # -- messages ---------------------------------------------------------------------------------------------------

    @staticmethod
    def _download():
        QDesktopServices.openUrl(QUrl(DOWNLOAD))

    def _say(self, text, button=None, act=None):
        QgsMessageLog.logMessage(text, "Terraflux", Qgis.MessageLevel.Warning)
        if self.iface is None:
            return
        bar = self.iface.messageBar()
        item = bar.createMessage("Terraflux", text)
        if button:
            b = QPushButton(button, item)
            b.clicked.connect(lambda: act())
            item.layout().addWidget(b)
        bar.pushWidget(item, Qgis.MessageLevel.Warning)
