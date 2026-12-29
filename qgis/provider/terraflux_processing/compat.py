# SPDX-License-Identifier: GPL-3.0-or-later
"""The names that changed place between QGIS 3 and QGIS 4, looked up once."""

from qgis.core import (
    Qgis,
    QgsProcessing,
    QgsProcessingParameterDefinition,
    QgsProcessingParameterFile,
    QgsProcessingParameterNumber,
)


def _first(*places):
    for holder, names in places:
        try:
            for name in names.split("."):
                holder = getattr(holder, name)
            return holder
        except AttributeError:
            continue
    raise ImportError(f"this QGIS has none of {[n for _, n in places]}")


RASTER = _first((Qgis, "ProcessingSourceType.Raster"), (QgsProcessing, "TypeRaster"))
VECTOR = _first((Qgis, "ProcessingSourceType.Vector"), (QgsProcessing, "TypeVector"))
VECTOR_ANY = _first((Qgis, "ProcessingSourceType.VectorAnyGeometry"), (QgsProcessing, "TypeVectorAnyGeometry"))
VECTOR_POINT = _first((Qgis, "ProcessingSourceType.VectorPoint"), (QgsProcessing, "TypeVectorPoint"))
VECTOR_LINE = _first((Qgis, "ProcessingSourceType.VectorLine"), (QgsProcessing, "TypeVectorLine"))
VECTOR_POLYGON = _first((Qgis, "ProcessingSourceType.VectorPolygon"), (QgsProcessing, "TypeVectorPolygon"))
ADVANCED = _first((Qgis, "ProcessingParameterFlag.Advanced"), (QgsProcessingParameterDefinition, "FlagAdvanced"))
INTEGER = _first((Qgis, "ProcessingNumberParameterType.Integer"), (QgsProcessingParameterNumber, "Integer"))
DOUBLE = _first((Qgis, "ProcessingNumberParameterType.Double"), (QgsProcessingParameterNumber, "Double"))
FILE = _first((Qgis, "ProcessingFileParameterBehavior.File"), (QgsProcessingParameterFile, "File"))
FOLDER = _first((Qgis, "ProcessingFileParameterBehavior.Folder"), (QgsProcessingParameterFile, "Folder"))
GEOMETRY = {"any": VECTOR_ANY, "point": VECTOR_POINT, "line": VECTOR_LINE, "polygon": VECTOR_POLYGON}
