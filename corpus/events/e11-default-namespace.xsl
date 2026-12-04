<xsl:stylesheet version='3.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform' xmlns:xs='http://www.w3.org/2001/XMLSchema' xmlns:x='urn:x' exclude-result-prefixes='xs'>
<xsl:mode streamable='yes'/>
<xsl:template match='/'><root xmlns='urn:d'><xsl:apply-templates select='cat/*'/><plain xmlns=''><inner xmlns='urn:d'/></plain></root></xsl:template>
<xsl:template match='*'><xsl:copy><xsl:value-of select='@id'/></xsl:copy></xsl:template>
</xsl:stylesheet>
