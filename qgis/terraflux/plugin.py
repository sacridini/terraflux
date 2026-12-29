# SPDX-License-Identifier: GPL-3.0-or-later
"""The plugin: loads the Processing provider that comes with the Terraflux installed on this computer."""

import importlib
import sys

from qgis.core import Qgis, QgsApplication, QgsMessageLog, QgsSettings
from qgis.PyQt.QtCore import QUrl
from qgis.PyQt.QtGui import QDesktopServices
from qgis.PyQt.QtWidgets import QPushButton

from . import locate

DOWNLOAD = "https://github.com/sacridini/terraflux/releases/latest"
PROGRAM = "terraflux/program"    # the setting that names another terraflux


class TerrafluxPlugin:
    def __init__(self, iface):
        self.iface = iface
        self.provider = None
        self._folder = None

    def initGui(self):
        self.initProcessing()

    def initProcessing(self):
        """Also what qgis_process calls, without a window."""
        found = locate.find(QgsSettings().value(PROGRAM, "", type=str))
        if found is None:
            self._say("Terraflux is not installed on this computer: its tools need it.", "Download", DOWNLOAD)
            return
        if found.tools is None:
            self._say(f"{found.program} has no QGIS tools: update Terraflux.", "Download", DOWNLOAD)
            return
        try:
            self._folder = str(found.tools)
            sys.path.insert(0, self._folder)
            package = importlib.import_module(locate.PACKAGE)
            self.provider = package.provider(str(found.program))
        except Exception as e:  # noqa: BLE001 (a broken installation must not stop QGIS)
            self._forget()
            self._say(f"The tools of {found.program} were not loaded: {e}")
            return
        QgsApplication.processingRegistry().addProvider(self.provider)

    def unload(self):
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

    def _say(self, text, button=None, url=None):
        QgsMessageLog.logMessage(text, "Terraflux", Qgis.MessageLevel.Warning)
        if self.iface is None:
            return
        bar = self.iface.messageBar()
        item = bar.createMessage("Terraflux", text)
        if button:
            b = QPushButton(button, item)
            b.clicked.connect(lambda: QDesktopServices.openUrl(QUrl(url)))
            item.layout().addWidget(b)
        bar.pushWidget(item, Qgis.MessageLevel.Warning)
